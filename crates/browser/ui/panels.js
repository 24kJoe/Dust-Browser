"use strict";
// The toolbar's own buttons, the bookmarks bar, the side panels, and the pages for downloads, extensions and profiles.
const COLORS = ["grey", "blue", "red", "yellow", "green", "pink", "purple", "teal"];
const icon = (glyph, label, onclick, className = "") => { const b = button(glyph, onclick, `icon ${className}`); b.ariaLabel = b.title = label; return b; };
const person = p => { const node = el("span", { className: "person", textContent: [...p.name][0]?.toUpperCase() ?? "?" }); node.dataset.color = p.color; return node; };
const pictureOf = (image, glyph = "\uE774") => image ? el("span", { className: "site" }, el("img", { src: image, alt: "" })) : el("span", { className: "site icon", textContent: glyph });
const openPanel = name => { if (state.panel !== name) send("panel", { name }); };
let bookmarks = [], ownPicture = null, extensionPictures = {};

// Toolbar buttons

const buttons = {
  extensions: ["\uEA86", "Extensions", e => send("extensions_menu", below(e.currentTarget))],
  private: ["\uE727", "New private window (Ctrl+Shift+N)", () => send("shortcut", { name: "private_window" })],
  history: ["\uE81C", "History panel", () => send("panel", { name: "history" })],
  bookmarks: ["\uE728", "Bookmarks panel", () => send("panel", { name: "bookmarks" })],
  copy_link: ["\uE71B", "Copy this page's link", () => send("copy_link")],
  devtools: ["\uE943", "Developer tools (F12)", () => send("shortcut", { name: "dev_tools" })],
  media: ["\uEC4F", "Music and video", () => send("panel", { name: "media" })],
  downloads: ["\uE896", "Downloads (Ctrl+J)", () => send("show_downloads")],
  find: ["\uE721", "Find in page (Ctrl+F)", () => send("shortcut", { name: "find" })],
  print: ["\uE749", "Print (Ctrl+P)", () => send("shortcut", { name: "print" })],
  focus: ["\uE7B3", "Focus on this tab (Ctrl+Shift+F)", () => send("shortcut", { name: "focus_mode" })],
  customize: ["\uE790", "Customize Dust", () => send("panel", { name: "customize" })],
  profile: ["", "Profile", e => send("profile_menu", below(e.currentTarget))],
};
let shownButtons = "";
function showButtons() {
  const { look, profile } = state;
  const key = JSON.stringify([look.buttons, profile, state.extensions]);
  if (key !== shownButtons && !carried) {
    shownButtons = key;
    $("buttons").replaceChildren(...look.buttons.flatMap(name => {
      if (name.startsWith("ext:")) return extensionButton(name);
      const [glyph, label, does] = buttons[name];
      const node = icon(glyph, name === "profile" ? `Profile: ${profile.name}` : label, does);
      node.dataset.button = name;
      if (name === "profile") node.append(person(profile));
      return node;
    }));
  }
  const at = name => $("buttons").querySelector(`[data-button="${name}"]`);
  for (const name of ["history", "bookmarks", "media", "customize"]) at(name)?.classList.toggle("on", state.panel === name || name === "media" && state.playing);
  const active = state.downloads.filter(d => d.active), known = active.filter(d => d.total > 0), sum = what => known.reduce((n, d) => n + d[what], 0);
  at("downloads")?.classList.toggle("busy", !!active.length);
  at("downloads")?.style.setProperty("--done", known.length ? `${Math.round(sum("received") / sum("total") * 100)}%` : "100%");
}

/** An extension's own button. One that is switched off has none. */
function extensionButton(name) {
  const id = name.slice(4), x = state.extensions.find(x => x.id === id);
  if (!x?.on) return [];
  const node = icon("", x.name, () => send("extension_open", { id, page: x.popup || !x.options ? "popup" : "options" }));
  node.append(pictureOf(extensionPictures[id], "\uEA86"));
  node.dataset.button = name;
  return [node];
}

// Buttons can be carried to another place in the toolbar.
let carried = null;
$("buttons").onpointerdown = e => {
  const node = e.target.closest("[data-button]");
  if (node && e.button === 0) carried = { node, x: e.clientX, live: false };
};
addEventListener("pointermove", e => {
  if (!carried) return;
  const { node } = carried;
  if (!carried.live) {
    if (Math.abs(e.clientX - carried.x) < 6) return;
    carried.live = true;
    node.setPointerCapture(e.pointerId);
    node.classList.add("carried");
  }
  const over = [...$("buttons").children].find(b => { const r = b.getBoundingClientRect(); return b !== node && e.clientX >= r.left && e.clientX < r.right; });
  if (!over) return;
  const r = over.getBoundingClientRect(), after = e.clientX > r.left + r.width / 2;
  if ((after ? over.nextSibling : over) !== node && (after ? over : over.previousSibling) !== node) over[after ? "after" : "before"](node);
});
const drop = e => {
  if (!carried) return;
  const { node, live } = carried;
  carried = null;
  if (!live) return;
  node.classList.remove("carried");
  if (e.type === "pointercancel") { shownButtons = ""; return showButtons(); }
  addEventListener("click", e => { e.stopPropagation(); e.preventDefault(); }, { capture: true, once: true, signal: AbortSignal.timeout(50) });
  // Buttons that are not showing keep their place in the list.
  const shown = [...$("buttons").children].map(b => b.dataset.button), rest = state.look.buttons.filter(b => b !== node.dataset.button);
  const next = shown[shown.indexOf(node.dataset.button) + 1];
  send("place_button", { name: node.dataset.button, to: next ? rest.indexOf(next) : rest.length });
};
addEventListener("pointerup", drop);
addEventListener("pointercancel", drop);

// Developer tools: the engine draws them on top of this, inside the edge and below the line with the buttons.

function showTools() {
  const { tools } = state, node = $("tools");
  node.hidden = !tools;
  if (!tools) return;
  for (const side of ["left", "top", "width", "height"]) node.style[side] = `${tools[side] / devicePixelRatio}px`;
  node.dataset.side = tools.side;
  for (const side of ["right", "bottom"]) $(`tools-${side}`).ariaPressed = String(tools.side === side);
}
for (const side of ["right", "bottom", "window"]) $(`tools-${side}`).onclick = () => send("tools_side", { side });
$("tools-close").onclick = () => send("tools_close");
$("tools-edge").onpointerdown = e => { if (e.button === 0) e.target.setPointerCapture(e.pointerId); };
let toolsSize = 0;
$("tools-edge").onpointermove = e => {
  if (!e.target.hasPointerCapture(e.pointerId) || !state.tools) return;
  const r = $("tools").getBoundingClientRect(), size = state.tools.side === "bottom" ? r.bottom - e.clientY : r.right - e.clientX;
  if (!toolsSize) requestAnimationFrame(() => { send("tools_size", { size: Math.max(0, Math.round(toolsSize * devicePixelRatio)) }); toolsSize = 0; });
  toolsSize = size || 1;
};

// Chrome's store

function showStore() {
  const { store } = state;
  $("store").hidden = !store;
  if (!store) return;
  $("store-text").textContent = store.busy ? "Getting the extension and checking its signature…" : store.added ? "You have this extension." : "This extension can be added to Dust.";
  $("store-add").textContent = store.busy ? "One moment" : store.added ? "Get newest version" : "Add to Dust";
  $("store-add").disabled = store.busy;
}
$("store-add").onclick = () => send("store_add");

// Bookmarks bar

let shownBookmarks = null;
function showBookmarks() {
  $("bookmarks").hidden = !state.look.bookmarks_bar || !bookmarks.length;
  if (shownBookmarks === bookmarks) return;
  shownBookmarks = bookmarks;
  $("bookmark-row").replaceChildren(...bookmarks.map(({ entry, icon: image }) => {
    const node = button("", () => send("open", { url: entry.url }));
    node.append(pictureOf(image), el("span", { className: "name", textContent: entry.title || entry.url }));
    node.title = `${entry.title}\n${entry.url}`;
    onBookmark(node, entry);
    return node;
  }));
  if (state.panel === "bookmarks") askList("favorites");
}
function onBookmark(node, entry) {
  node.onauxclick = e => { if (e.button === 1) send("open_behind", { url: entry.url }); };
  node.onmousedown = e => { if (e.button === 1) e.preventDefault(); };
  node.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); send("favorite_menu", { url: entry.url, ...at(e) }); };
}
$("all-bookmarks").onclick = () => send("panel", { name: "bookmarks" });

// The side panel

let shownPanel = null, syncPanel = () => {};
$("panel-close").onclick = () => send("panel", { name: null });
$("panel").onkeydown = e => { if (e.key === "Escape") send("panel", { name: null }); };
function showPanel() {
  const name = state.fullscreen ? null : state.panel;
  $("panel").hidden = !name;
  if (name !== shownPanel) {
    shownPanel = name;
    syncPanel = () => {};
    $("panel-body").replaceChildren(...(name ? panels[name]() : []));
    $("panel-body").scrollTop = 0;
    $("panel-title").textContent = { history: "History", bookmarks: "Bookmarks", media: "Music and video", customize: "Customize Dust" }[name] ?? "";
    if (name && byMouse()) play($("panel-body"), [{ opacity: 0, transform: "translateX(12px)" }, { opacity: 1, transform: "none" }], 180);
  }
  const on = state.look.buttons.includes(name);
  $("panel-pin").textContent = on ? "\uE841" : "\uE718";
  $("panel-pin").title = $("panel-pin").ariaLabel = on ? "Unpin from toolbar" : "Pin to toolbar";
  $("panel-pin").ariaPressed = String(on);
  syncPanel();
}
$("panel-pin").onclick = () => setLook(l => { l.buttons = l.buttons.includes(state.panel) ? l.buttons.filter(b => b !== state.panel) : [...l.buttons, state.panel]; });
const heading = text => el("h3", { textContent: text });
const setting = (label, ...controls) => el("div", { className: "setting" }, el("span", { textContent: label }), ...controls);
const toggle = (label, on, onchange) => el("input", { type: "checkbox", className: "switch", role: "switch", ariaLabel: label, checked: on, onchange });

let listQuery = "";
const askList = kind => send("library", { kind, query: listQuery });
function listPanel(kind, label, ...more) {
  listQuery = "";
  const search = el("input", { className: "box", placeholder: label, ariaLabel: label, spellcheck: false });
  search.oninput = () => { listQuery = search.value; askList(kind); };
  askList(kind);
  return [search, el("div", { id: "panel-list" }), ...more];
}
const dayOf = seconds => {
  const day = new Date(seconds * 1000), today = new Date();
  const past = Math.round((new Date(today.toDateString()) - new Date(day.toDateString())) / 864e5);
  return past === 0 ? "Today" : past === 1 ? "Yesterday" : day.toLocaleDateString([], { weekday: "long", month: "long", day: "numeric", ...(day.getFullYear() === today.getFullYear() ? {} : { year: "numeric" }) });
};
/** Puts a line with the day above the first thing of each day. */
const byDay = (items, make) => { let last = ""; return items.flatMap(item => { const day = dayOf(item.at), node = make(item); if (day === last) return [node]; last = day; return [el("div", { className: "day", textContent: day }), node]; }); };
function showPanelList(kind, query, items) {
  const list = $("panel-list");
  if (!list || query !== listQuery || { history: "history", bookmarks: "favorites" }[state.panel] !== kind) return;
  const icons = new Map(bookmarks.map(b => [b.entry.url, b.icon]));
  const make = item => {
    const open = button("", () => send("open", { url: item.url }), "open");
    const small = kind === "history" ? new Date(item.at * 1000).toLocaleTimeString([], { timeStyle: "short" }) + " · " + item.url.replace(/^https?:\/\/(www\.)?/, "") : item.url.replace(/^https?:\/\/(www\.)?/, "");
    if (kind === "favorites") open.append(pictureOf(icons.get(item.url)));
    open.append(el("span", { className: "words" }, el("span", { textContent: item.title || item.url }), el("small", { textContent: small })));
    open.title = item.url;
    if (kind === "favorites") onBookmark(open, item); else open.onauxclick = e => { if (e.button === 1) send("open_behind", { url: item.url }); };
    const change = kind === "favorites" ? [icon("\uE70F", `Rename or change ${item.title}`, e => send("favorite_menu", { url: item.url, ...at(e) }), "quiet")] : [];
    return el("div", { className: "row" }, open, ...change, icon("\uE711", `Remove ${item.title || item.url}`, () => { send("remove", { kind, entry: item }); askList(kind); }, "quiet"));
  };
  list.replaceChildren(...(kind === "history" ? byDay(items, make) : items.map(make)));
  if (!items.length) list.append(el("p", { textContent: listQuery ? "Nothing matches." : kind === "history" ? "Pages you visit appear here." : "Click the star in the address bar to keep a page here." }));
}

const panels = {
  history() {
    let last = state.address;
    syncPanel = () => { if (!state.loading && state.address !== last) { last = state.address; setTimeout(() => shownPanel === "history" && askList("history"), 300); } };
    if (state.private) return [el("p", { textContent: "Private windows keep no history. This is the history of your normal windows." }), ...listPanel("history", "Search history")];
    return listPanel("history", "Search history", button("Clear history", () => send("clear_history"), "soft wide"));
  },
  bookmarks: () => listPanel("favorites", "Search bookmarks"),
  media() { send("media"); return [el("div", { id: "media-list" })]; },
  customize,
};

// Music and video in any tab

const mediaNodes = new Map();
setInterval(() => { if (state?.panel === "media" && !document.hidden) send("media"); }, 1000);
const clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
function showMedia(items) {
  const list = $("media-list");
  if (!list) return;
  if (!list.isConnected || !list.childElementCount) mediaNodes.clear();
  for (const [id, m] of mediaNodes) if (!items.some(i => i.id === id)) { m.node.remove(); mediaNodes.delete(id); }
  for (const item of items) {
    if (!mediaNodes.has(item.id)) { const m = makeMedia(item.id); mediaNodes.set(item.id, m); list.append(m.node); }
    mediaNodes.get(item.id).show(item);
  }
  $("no-media")?.remove();
  if (!items.length) list.append(el("div", { id: "no-media", className: "empty" }, el("span", { className: "icon", textContent: "\uEC4F" }), el("b", { textContent: "Nothing is playing" }), el("p", { textContent: "Play music or a video in any tab, and control it from here." })));
}
function makeMedia(id) {
  const act = (action, value = 0) => send("media_action", { id, action, value });
  const control = (name, glyph, label, does) => { const b = icon(glyph, label, does); b.dataset.act = name; return b; };
  const image = el("span"), name = el("span", { className: "name" }), by = el("small");
  const seek = el("input", { type: "range", min: 0, step: 1, ariaLabel: "Position" }), volume = el("input", { type: "range", min: 0, max: 100, ariaLabel: "Volume" });
  seek.dataset.act = "seek"; volume.dataset.act = "volume";
  seek.onchange = () => { act("seek", Number(seek.value)); seek.blur(); };
  volume.oninput = () => act("volume", volume.value / 100);
  volume.onchange = () => volume.blur();
  const now = el("span"), end = el("span"), note = el("p", { textContent: "This site doesn't let Dust pause its sound, but you can mute the tab." });
  const toggle = control("toggle", "\uE768", "Play", () => act("toggle")), mute = control("mute", "\uE767", "Mute tab", () => send("tab_action", { id, action: "mute" }));
  const float = control("float", "\uEE49", "Float the video above everything", () => act("float"));
  const back = control("back", "\uED3C", "Back 10 seconds", () => act("skip", -10)), forward = control("forward", "\uED3D", "Forward 10 seconds", () => act("skip", 10));
  const times = el("div", { className: "times" }, now, end), loud = el("div", { className: "volume" }, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE993" }), volume);
  const node = el("section", { className: "media" }, el("div", { className: "what" }, image, el("div", { className: "words" }, name, by), icon("\uE8A7", "Go to this tab", () => send("go_to_tab", { id }))),
    seek, times, el("div", { className: "controls" }, float, back, toggle, forward, mute), loud, note);
  return { node, show({ tab, icon: shown, muted, media }) {
    image.replaceChildren(pictureOf(shown));
    name.textContent = media?.title || tab; name.title = name.textContent;
    by.textContent = media?.artist || (media ? tab : "");
    for (const part of [toggle, loud]) part.hidden = !media;
    for (const part of [seek, times, back, forward]) part.hidden = !media?.length;
    float.hidden = !media?.picture;
    note.hidden = !!media;
    mute.textContent = muted ? "\uE74F" : "\uE767"; mute.ariaLabel = mute.title = muted ? "Unmute tab" : "Mute tab";
    if (!media) return;
    toggle.textContent = media.paused ? "\uE768" : "\uE769"; toggle.ariaLabel = toggle.title = media.paused ? "Play" : "Pause";
    seek.max = media.length;
    if (document.activeElement !== seek) seek.value = media.at;
    if (document.activeElement !== volume) volume.value = Math.round(media.volume * 100);
    now.textContent = clock(media.at); end.textContent = clock(media.length);
  } };
}

// Customize

let lookTimer = 0;
/** Changes the look. While a color is being dragged, only the newest one is sent. */
function setLook(change) {
  const look = structuredClone(state.look);
  change(look);
  state.look = look;
  clearTimeout(lookTimer);
  lookTimer = setTimeout(() => send("set_look", { look }), 30);
}
const PLAIN = { color: null, light: {}, dark: {}, corners: 9, font: "system" };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const PART_NAMES = { strip: "Row of tabs", bar: "Toolbar and panels", field: "Address box and fields", page: "Dust's own pages", text: "Text", accent: "Buttons and highlights", line: "Thin lines", mote: "Dust in the air" };
const BUTTON_NAMES = { extensions: "Extensions", private: "Private window", history: "History", bookmarks: "Bookmarks", copy_link: "Copy link", devtools: "Developer tools", media: "Music and video", downloads: "Downloads", find: "Find in page", print: "Print", focus: "Focus mode", customize: "Customize", profile: "Profile" };

function customize() {
  const syncs = [];
  /** A control, and how it follows the look when something else changes it. */
  const follow = (node, sync) => { syncs.push(() => { if (document.activeElement !== node || node.type === "checkbox") sync(node); }); return node; };
  const segments = (label, options, now, choose) => {
    const node = el("div", { className: "segments", role: "group", ariaLabel: label }, ...options.map(([value, text]) => { const b = button(text, () => choose(value)); b.dataset.value = value; return b; }));
    syncs.push(() => { for (const b of node.children) b.ariaPressed = String(b.dataset.value === String(now())); });
    return node;
  };
  const range = (label, max, now, choose) => setting(label, follow(el("input", { type: "range", min: 0, max, ariaLabel: label, oninput: e => choose(Number(e.target.value)) }), n => { n.value = now(); }));
  const flip = (label, now, choose) => setting(label, follow(toggle(label, now(), e => choose(e.target.checked)), n => { n.checked = now(); }));
  const lookFlip = (label, name) => flip(label, () => state.look[name], on => setLook(l => { l[name] = on; }));
  const mode = () => state.dark ? "dark" : "light";
  const swatch = (label, one, two, onclick) => { const b = button("", onclick, "swatch"); b.title = b.ariaLabel = label; b.style.setProperty("--one", one); b.style.setProperty("--two", two); return b; };

  const swatches = state.settings.swatches.map(([name, color]) => {
    const b = swatch(name, color || "#1d6478", color ? `color-mix(in srgb, ${color} 25%, white)` : "#e7e4e0", () => setLook(l => { l.style.color = color || null; }));
    syncs.push(() => { b.ariaPressed = String((state.look.style.color ?? "") === color); });
    return b;
  });
  const anyColor = follow(el("input", { type: "color", ariaLabel: "Any color", oninput: e => setLook(l => { l.style.color = e.target.value; }) }), n => { n.value = state.look.style.color ?? state.colors.accent; });

  const which = heading("");
  syncs.push(() => { which.textContent = `Every part, ${state.dark ? "dark" : "light"} look`; });
  const parts = Object.entries(PART_NAMES).map(([part, label]) => {
    const input = follow(el("input", { type: "color", ariaLabel: label, oninput: e => setLook(l => { l.style[mode()][part] = e.target.value; }) }), n => { n.value = state.look.style[mode()][part] ?? state.colors[part === "text" ? "page-text" : part]; });
    input.dataset.part = part;
    const undo = icon("\uE7A7", `${label}: back to normal`, () => setLook(l => { delete l.style[mode()][part]; }));
    syncs.push(() => { undo.disabled = !(part in state.look.style[mode()]); });
    return setting(label, undo, input);
  });

  const font = follow(el("select", { ariaLabel: "Letters", onchange: e => { setLook(l => { l.style.font = e.target.value; }); e.target.blur(); } }, ...Object.entries(FONTS).map(([value, [name]]) => el("option", { value, textContent: name }))), n => { n.value = state.look.style.font; });

  const list = el("div");
  let shownList = "";
  syncs.push(() => {
    const { buttons: on } = state.look, key = on.join();
    if (key === shownList) return;
    shownList = key;
    const focused = document.activeElement?.dataset?.key;
    const move = (name, by) => setLook(l => { const i = l.buttons.indexOf(name); l.buttons.splice(i + by, 0, ...l.buttons.splice(i, 1)); });
    list.replaceChildren(...[...on, ...state.settings.buttons.filter(b => !on.includes(b))].map((name, i) => {
      const label = BUTTON_NAMES[name] ?? state.extensions.find(x => name === `ext:${x.id}`)?.name ?? "Extension", shown = on.includes(name);
      const box = toggle(label, shown, e => setLook(l => { if (e.target.checked) l.buttons.push(name); else l.buttons = l.buttons.filter(b => b !== name); }));
      box.dataset.toggle = name; box.dataset.key = `${name} on`;
      const left = icon("\uE70E", `Move ${label} to the left`, () => move(name, -1)), right = icon("\uE70D", `Move ${label} to the right`, () => move(name, 1));
      left.dataset.key = `${name} left`; right.dataset.key = `${name} right`;
      left.disabled = i === 0; right.disabled = i === on.length - 1;
      return setting(label, ...(shown ? [left, right] : []), box);
    }));
    if (focused) list.querySelector(`[data-key="${focused}"]`)?.focus();
  });

  const file = el("input", { type: "file", accept: "image/*", hidden: true });
  file.onchange = async () => {
    try { send("set_background", { picture: await shrink(file.files[0]) }); }
    catch { problem.textContent = "This picture couldn't be read. Try a JPG, PNG or WebP file."; }
    file.value = "";
  };
  const problem = el("p"), noPicture = button("Remove picture", () => send("set_background", { picture: null }), "soft wide");
  const dim = range("Darken the picture", 90, () => state.look.dim, v => setLook(l => { l.dim = v; }));
  syncs.push(() => { noPicture.hidden = dim.hidden = !state.look.picture; });

  const name = el("input", { id: "theme-name", className: "box", placeholder: "Name of your theme", ariaLabel: "Name of your theme", maxLength: 40 });
  const save = button("Save this theme", () => {
    const title = name.value.trim() || `My theme ${state.look.saved.length + 1}`;
    setLook(l => { l.saved = [...l.saved.filter(s => s.name !== title), { name: title, style: l.style }]; });
    name.value = "";
  }, "primary wide");
  save.id = "save-theme";
  const saved = el("div");
  let shownSaved = "";
  syncs.push(() => {
    const key = JSON.stringify([state.look.saved, state.look.style]);
    if (key === shownSaved) return;
    shownSaved = key;
    saved.replaceChildren(...state.look.saved.map(s => {
      const use = button("", () => setLook(l => { l.style = structuredClone(s.style); }), "open");
      use.dataset.theme = s.name;
      const dot = el("span", { className: "person" });
      dot.style.setProperty("--c", s.style[mode()].strip ?? s.style.color ?? "#1d6478");
      use.append(dot, el("span", { className: "words", textContent: s.name + (same(s.style, state.look.style) ? " (in use)" : "") }));
      return el("div", { className: "row" }, use, icon("\uE711", `Delete ${s.name}`, () => setLook(l => { l.saved = l.saved.filter(x => x.name !== s.name); }), "quiet"));
    }));
  });

  syncPanel = () => syncs.forEach(sync => sync());
  return [
    ...(state.private ? [el("p", { textContent: "Private windows keep their own colors. Your choices show in normal windows." })] : []),
    el("div", { className: "preview", ariaHidden: "true" }, el("div", { className: "p-strip" }, el("i"), el("i")), el("div", { className: "p-bar" }, el("i"), el("b")), el("div", { className: "p-page" }, "Aa", el("small", { textContent: "How it looks" }))),
    segments("Light or dark", [["Light", "Light"], ["Dark", "Dark"], ["System", "Device"]], () => state.settings.theme, theme => send("set_theme", { theme })),
    heading("Color"), el("div", { className: "swatches" }, ...swatches), setting("Any color you like", anyColor),
    button("Surprise me", () => setLook(l => { const [r, g, b] = crypto.getRandomValues(new Uint8Array(3)); l.style = { ...l.style, color: `#${[r, g, b].map(v => v.toString(16).padStart(2, "0")).join("")}`, light: {}, dark: {} }; }), "soft wide"),
    which, ...parts, el("p", { textContent: "Where your text color would be hard to read, Dust uses a clearer one." }),
    heading("Shape and letters"), range("Round corners", 20, () => state.look.style.corners, v => setLook(l => { l.style.corners = v; })), setting("Letters", font),
    segments("Space", [["compact", "Compact"], ["normal", "Normal"], ["roomy", "Roomy"]], () => state.look.density, d => setLook(l => { l.density = d; })),
    heading("My themes"), saved, name, save, button("Back to Dust's own look", () => setLook(l => { l.style = structuredClone(PLAIN); }), "soft wide"),
    heading("Toolbar"), el("p", { textContent: "Drag a button in the toolbar to move it, or right-click it to unpin it." }), lookFlip("Bookmarks bar", "bookmarks_bar"), lookFlip("Address on the left", "address_left"), list,
    heading("Homepage"), button("Choose your own picture", () => file.click(), "soft wide"), file, problem, noPicture, dim,
    lookFlip("Clock and date", "clock"), lookFlip("Dust in the air", "motes"), lookFlip("Bookmarks", "home_bookmarks"),
    flip("Frequently visited sites", () => state.settings.frequent, on => send("set_frequent", { on })),
  ];
}
/** A picture small enough to keep, and big enough for any screen. */
async function shrink(file) {
  const picture = await createImageBitmap(file), scale = Math.min(1, 2560 / Math.max(picture.width, picture.height));
  const canvas = el("canvas", { width: Math.round(picture.width * scale), height: Math.round(picture.height * scale) });
  canvas.getContext("2d").drawImage(picture, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", 0.86);
}

// Downloads

const FILE_KINDS = [
  ["\uE8B9", "pink", /\.(jpe?g|png|gif|webp|avif|heic|bmp|svg|ico|tiff?|psd)$/i], ["\uE714", "purple", /\.(mp4|mkv|webm|mov|avi|m4v|wmv)$/i], ["\uEC4F", "teal", /\.(mp3|wav|flac|m4a|ogg|opus|aac)$/i],
  ["\uE8B7", "yellow", /\.(zip|rar|7z|tar|gz|xz|iso|cab)$/i], ["\uE8A5", "red", /\.pdf$/i], ["\uE9F9", "green", /\.(xlsx?|csv|ods)$/i], ["\uE8A5", "blue", /\.(docx?|odt|txt|rtf|md|pptx?|epub)$/i],
  ["\uECAA", "grey", /\.(exe|msi|msix|bat|cmd|ps1|jar)$/i], ["\uE943", "grey", /\.(js|ts|json|html?|css|py|rs|c|cpp|java|xml)$/i],
];
const fileNodes = new Map();
let fileQuery = "", shownFiles = "";
views.downloads = () => {
  fileQuery = shownFiles = ""; fileNodes.clear();
  const search = el("input", { id: "file-search", className: "box", placeholder: "Search downloads", ariaLabel: "Search downloads", spellcheck: false });
  search.oninput = () => { fileQuery = search.value; shownFiles = ""; showFiles(); };
  const sheet = page("Downloads", search, el("div", { id: "files" }));
  sheet.classList.add("wider");
  sheet.querySelector(".head").lastChild.before(button("Open folder", () => send("downloads_folder")), button("Clear list", () => send("downloads_clear")));
  return sheet;
};
const allFiles = () => [...state.downloads, ...state.log].sort((a, b) => b.active - a.active || b.at - a.at);
function showFiles() {
  const list = $("files");
  if (!list) return;
  const words = fileQuery.toLowerCase().split(/\s+/).filter(Boolean);
  const files = allFiles().filter(f => words.every(w => `${f.name} ${f.from}`.toLowerCase().includes(w)));
  // The cards are only put in place again when the list itself changed, so that a button never moves under the mouse.
  const order = files.map(f => f.id).join() + fileQuery;
  const before = new Set(fileNodes.keys());
  for (const f of files) {
    if (!fileNodes.has(f.id)) fileNodes.set(f.id, makeFile(f.id));
    fileNodes.get(f.id).show(f);
    before.delete(f.id);
  }
  before.forEach(id => fileNodes.delete(id));
  if (order !== shownFiles || !list.childElementCount) {
    shownFiles = order;
    list.replaceChildren(...byDay(files, f => fileNodes.get(f.id).node));
    if (!files.length) list.append(el("div", { className: "empty" }, el("span", { className: "icon", textContent: words.length ? "\uE721" : "\uE896" }), el("b", { textContent: words.length ? "Nothing matches" : "No downloads yet" }),
      el("p", { textContent: words.length ? "Try another part of the file's name, or the site it came from." : state.private ? "Files you download in this private window are listed here until you close it. The files themselves stay." : "Files you download are listed here, with buttons to open them or find them again." })));
  }
}
function makeFile(id) {
  const type = el("span", { className: "type icon", ariaHidden: "true" }), name = el("div", { className: "name" }), about = el("div", { className: "about" }), bar = el("progress"), does = el("div", { className: "does" });
  const node = el("section", { className: "file" }, type, el("div", {}, name, about, bar), does);
  let shown = "";
  return { node, show(f) {
    const [glyph, color] = FILE_KINDS.find(([, , names]) => names.test(f.name)) ?? ["\uE7C3", "grey"];
    type.textContent = glyph; node.dataset.color = color;
    name.textContent = f.name; name.title = f.name;
    const left = f.speed > 0 && f.total > 0 ? (f.total - f.received) / f.speed : 0;
    const time = new Date(f.at * 1000).toLocaleTimeString([], { timeStyle: "short" });
    about.textContent = f.missing ? "Moved or deleted" : [f.status, f.active && !f.paused && f.speed > 0 ? `${(f.speed / 1e6).toFixed(1)} MB/s` : "",
      f.active && !f.paused && left ? left < 60 ? `${Math.ceil(left)} seconds left` : left < 3600 ? `${Math.ceil(left / 60)} minutes left` : `${(left / 3600).toFixed(1)} hours left` : "", f.active ? "" : time].filter(Boolean).join(" · ");
    bar.hidden = !f.active;
    if (f.total > 0) { bar.max = f.total; bar.value = f.received; } else bar.removeAttribute("value");
    node.classList.toggle("gone", f.missing);
    node.classList.toggle("bad", !f.active && !f.done && f.status !== "Canceled");
    const key = [f.active, f.paused, f.done, f.review, f.missing].join();
    if (key === shown) return;
    shown = key;
    const say = cmd => () => send(cmd, { id });
    does.replaceChildren(...[
      f.review && button("Review", say("download_review")),
      f.active && !f.review && icon(f.paused ? "\uE768" : "\uE769", f.paused ? "Continue" : "Pause", say("download_pause")),
      f.active && button("Cancel", say("download_cancel")),
      f.done && !f.missing && button("Open", say("download_open")),
      f.done && !f.missing && icon("\uE838", "Show in folder", say("download_show")),
      !f.active && icon("\uE711", "Remove from this list. The file stays.", say("download_remove")),
    ].filter(Boolean));
  } };
}

// Extensions

views.extensions = () => {
  const add = [button("Open Chrome's store", () => send("open_store"), "primary"), button("Add from file", () => send("extension_add", { folder: false })), button("Add from folder", () => send("extension_add", { folder: true }))];
  const cards = state.extensions.map(x => {
    const say = (cmd, more = {}) => () => send(cmd, { id: x.id, ...more });
    const actions = el("div", { className: "actions" }, ...[x.on && x.popup && button("Open", say("extension_open", { page: "popup" })), x.on && x.options && button("Options", say("extension_open", { page: "options" })), x.store && button(state.updating === x.id ? "Checking…" : "Update", say("extension_update")), button("Remove", say("extension_remove"))].filter(Boolean));
    return el("section", { className: "card item" }, el("div", {}, el("h2", { textContent: x.name }), el("p", { textContent: [`Version ${x.version}`, x.about].filter(Boolean).join(". ") })),
      toggle(`${x.name} is on`, x.on, e => send("extension_on", { id: x.id, on: e.target.checked })), ...(x.powers.length ? [el("ul", {}, ...x.powers.map(p => el("li", { textContent: p })))] : []), actions);
  });
  const none = el("div", { className: "empty" }, el("span", { className: "icon", textContent: "\uEA86" }), el("b", { textContent: "No extensions yet" }), el("p", { textContent: "Extensions add things to Dust, such as blocking ads or checking your spelling." }));
  return page("Extensions", el("p", { textContent: "Open Chrome's store, choose an extension and press Add to Dust. Dust checks the maker's signature and tells you what the extension can do before it is added. Some need Chrome itself and won't fully work. They never run in private windows." }),
    el("div", { className: "actions" }, ...add), el("div", { className: "sheet-gap" }), ...(cards.length ? cards : [none]));
};

// Profiles

const dots = (now, choose) => {
  const all = COLORS.map(c => { const b = button("", () => { all.forEach(x => { x.ariaPressed = String(x === b); }); choose(c); }); b.dataset.color = c; b.title = b.ariaLabel = `Color ${c}`; b.ariaPressed = String(c === now); return b; });
  return el("div", { className: "dots" }, ...all);
};
views.profiles = () => {
  const cards = state.profiles.map(p => {
    const mine = p.id === state.profile.id, name = el("input", { className: "box", value: p.name, ariaLabel: "Name of the profile", maxLength: 40 });
    const edit = color => send("profile_edit", { id: p.id, name: name.value, color });
    name.onchange = () => edit(p.color);
    const actions = el("div", { className: "actions" }, ...(mine ? [el("span", { textContent: "You are here" })] : [button("Open", () => send("profile_open", { id: p.id }), "primary")]), ...(mine || p.id === "first" ? [] : [button("Delete", () => send("profile_delete", { id: p.id }))]));
    return el("section", { className: "card" }, person(p), name, dots(p.color, edit), choice("radio", "start", "Open Dust with this one", p.id === state.start, () => send("profile_start", { id: p.id })), actions);
  });
  let color = COLORS[1 + state.profiles.length % 7];
  const name = el("input", { id: "profile-name", className: "box", placeholder: "Name, such as Work", ariaLabel: "Name of the new profile", maxLength: 40 });
  const create = () => send("profile_add", { name: name.value, color, open: true });
  name.onkeydown = e => { if (e.key === "Enter") create(); };
  const sheet = page("Profiles", el("p", { textContent: "Each profile has its own bookmarks, history, passwords, extensions and look, and opens in its own window. Profiles stay on this computer: Dust has no online account, so nothing is sent anywhere or shared between your devices." }),
    el("div", { className: "people" }, ...cards, el("section", { className: "card" }, el("span", { className: "person soft icon", textContent: "\uE710" }), name, dots(color, c => { color = c; }), button("Create and open", create, "primary"))));
  sheet.classList.add("wider");
  return sheet;
};

send("ready");
