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
  extensions: ["\uEA86", tr("Extensions"), e => send("extensions_menu", below(e.currentTarget))],
  private: ["\uE727", tr("New private window (Ctrl+Shift+N)"), () => send("shortcut", { name: "private_window" })],
  history: ["\uE81C", tr("History panel"), () => send("panel", { name: "history" })],
  bookmarks: ["\uE728", tr("Bookmarks panel"), () => send("panel", { name: "bookmarks" })],
  copy_link: ["\uE71B", tr("Copy this page's link"), () => send("copy_link")],
  devtools: ["\uE943", tr("Developer tools (F12)"), () => send("shortcut", { name: "dev_tools" })],
  media: ["\uEC4F", tr("Music and video"), () => send("panel", { name: "media" })],
  downloads: ["\uE896", tr("Downloads (Ctrl+J)"), e => send("files_menu", { asked: true, ...below(e.currentTarget) })],
  find: ["\uE721", tr("Find in page (Ctrl+F)"), () => send("shortcut", { name: "find" })],
  print: ["\uE749", tr("Print (Ctrl+P)"), () => send("shortcut", { name: "print" })],
  focus: ["\uE7B3", tr("Focus on this tab (Ctrl+Shift+F)"), () => send("shortcut", { name: "focus_mode" })],
  customize: ["\uE790", tr("Customize Dust"), () => send("panel", { name: "customize" })],
  profile: ["", tr("Profile"), e => send("profile_menu", below(e.currentTarget))],
};
// Some buttons only mean something at times, and are only there then.
const LINGER = 10 * 60 * 1000;
let heardAt = -LINGER, knownFiles = null;
const isNeeded = name => ({
  // The row of profiles above has it already.
  profile: () => $("people").hidden,
  extensions: () => state.extensions.length > 0,
  media: () => state.playing || state.panel === "media" || performance.now() - heardAt < LINGER,
  downloads: () => state.view === "downloads" || state.downloads.some(f => f.active || performance.now() - (knownFiles?.get(f.id) ?? -LINGER) < LINGER),
})[name]?.() ?? true;
/** Opens the list of downloads when one begins, ends or asks something. */
function followFiles() {
  if (state.playing) heardAt = performance.now();
  const before = knownFiles, now = performance.now();
  // For each file since when it is over, or that it is not.
  knownFiles = new Map(state.downloads.map(f => [f.id, f.active ? null : before ? before.get(f.id) ?? now : -LINGER]));
  if (!before) return;
  // One that waits for an answer has a question of its own below the toolbar.
  const news = state.downloads.some(f => !f.review && !before.has(f.id) || !f.active && before.get(f.id) === null && f.status !== tr("Canceled"));
  if (news && state.view !== "downloads" && !state.fullscreen) requestAnimationFrame(() => send("files_menu", { asked: false, ...below([$("buttons").querySelector('[data-button="downloads"]'), $("more")].find(b => b?.offsetWidth) ?? $("menu")) }));
}
setInterval(() => { if (state) fitButtons(); }, 30000);
// Buttons there is no room for wait behind one more button, the least used first.
const LEAST = ["print", "customize", "copy_link", "find", "devtools", "focus", "media", "private", "history", "bookmarks"];
function fitButtons() {
  if (!state || carried?.live) return;
  const all = [...$("buttons").children], width = innerWidth, rank = b => { const at = LEAST.indexOf(b.dataset.button); return at >= 0 ? at : { downloads: 98, extensions: 97 }[b.dataset.button] ?? 50; };
  const wanted = all.filter(b => isNeeded(b.dataset.button));
  const address = Math.max(230, Math.min(width * .46, 760)), left = [...$("back").parentNode.children].reduce((n, b) => n + (b.offsetWidth ? b.offsetWidth + 2 : 0), 0);
  const room = Math.floor((width - 40 - left - address - 34) / 34);
  const fits = wanted.length <= room ? wanted : [...wanted].sort((a, b) => rank(b) - rank(a)).slice(0, Math.max(0, room - 1));
  for (const b of all) b.hidden = !fits.includes(b);
  // Extensions and the button for all of them look like one thing.
  const together = all.filter(b => !b.hidden && (b.dataset.button.startsWith("ext:") || b.dataset.button === "extensions" && all.some(o => !o.hidden && o.dataset.button.startsWith("ext:"))));
  for (const b of all) { b.classList.toggle("together", together.includes(b)); b.classList.toggle("first", b === together[0]); b.classList.toggle("last", b === together.at(-1)); }
  $("more").hidden = fits.length === wanted.length;
}
$("more").onclick = e => {
  const names = [...$("buttons").children].filter(b => b.hidden && isNeeded(b.dataset.button));
  send("more_menu", { names: names.map(b => b.dataset.button), labels: names.map(b => b.ariaLabel.replace(/ \([^()]*\)$/, "")), ...below(e.currentTarget) });
};
/** One of them was chosen in that list. */
function pressButton(name) {
  if (name.startsWith("ext:")) return $("buttons").querySelector(`[data-button="${CSS.escape(name)}"]`)?.click();
  buttons[name]?.[2]({ currentTarget: $("more") });
}

// Every profile, before the tabs. Another one takes the place of this window.
let shownPeople = "";
function showPeople() {
  const { profiles, profile } = state;
  $("people").hidden = state.private || !!state.focus;
  const key = JSON.stringify([profiles, profile]);
  if (key === shownPeople || personHeld?.live) return;
  shownPeople = key;
  $("people").classList.toggle("many", profiles.length > 3);
  $("people").replaceChildren(...profiles.map((p, i) => {
    const mine = p.id === profile.id, node = button("", e => {
      if (mine) return send("profile_menu", startOfNode(e.currentTarget));
      node.ariaBusy = "true";
      setTimeout(() => { node.ariaBusy = null; }, 12000);
      send("profile_switch", { id: p.id });
    });
    node.append(person(p), el("span", { className: "name", dir: "auto", textContent: p.name }));
    node.dataset.color = p.color;
    node.dataset.person = p.id;
    node.ariaPressed = String(mine);
    node.title = mine ? tr("Profile: {0}", p.name) : i < 9 ? `${p.name} (Alt+${i + 1})` : p.name;
    node.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); send("person_menu", { id: p.id, ...at(e) }); };
    node.onkeydown = e => {
      if (!e.shiftKey || !["ArrowLeft", "ArrowRight"].includes(e.key)) return;
      e.preventDefault();
      const to = i + (e.key === "ArrowRight" ? 1 : -1) * WAY;
      if (to >= 0 && to < profiles.length) { send("profile_place", { id: p.id, to }); setTimeout(() => $("people").children[to]?.focus(), 120); }
    };
    return node;
  }));
}
// A profile is carried to another place in the row, or out of it to get a window of its own.
let personHeld = null;
$("people").addEventListener("pointerdown", e => {
  const node = e.target.closest("[data-person]");
  if (node && e.button === 0) { node.setPointerCapture(e.pointerId); personHeld = { node, id: e.pointerId, x: e.clientX, y: e.clientY, live: false, out: false }; }
});
addEventListener("pointermove", e => {
  const h = personHeld;
  if (!h || e.pointerId !== h.id) return;
  if (!h.live) {
    if (Math.hypot(e.clientX - h.x, e.clientY - h.y) < 6) return;
    h.live = true;
    h.node.setPointerCapture(e.pointerId);
    h.node.classList.add("carried");
    h.ghost = h.node.cloneNode(true);
    h.ghost.id = "person-ghost";
    document.body.append(h.ghost);
  }
  const row = $("people"), r = row.getBoundingClientRect(), out = e.clientY > r.bottom + 26 || e.clientY < r.top - 26 || e.clientX < r.left - 60 || e.clientX > r.right + 60;
  if (out !== h.out) { h.out = out; h.ghost.classList.toggle("out", out); }
  h.onto?.classList.remove("profile-target");
  h.onto = null;
  h.ghost.style.translate = `${e.clientX - 18}px ${e.clientY - 14}px`;
  if (out) return;
  const over = [...row.children].find(b => { const q = b.getBoundingClientRect(); return b !== h.node && e.clientX >= q.left && e.clientX < q.right; });
  if (!over) return;
  const q = over.getBoundingClientRect(), after = (e.clientX - q.left - q.width / 2) * WAY > 0;
  const middle = Math.abs(e.clientX - q.left - q.width / 2) < Math.min(18, q.width * .28);
  if (middle) {
    h.onto?.classList.remove("profile-target");
    h.onto = over;
    over.classList.add("profile-target");
    return;
  }
  h.onto?.classList.remove("profile-target");
  h.onto = null;
  if ((after ? over.nextSibling : over) !== h.node && (after ? over : over.previousSibling) !== h.node) moveTiles(row, () => over[after ? "after" : "before"](h.node), null);
});
const dropPerson = e => {
  const h = personHeld;
  if (!h || e.pointerId !== h.id) return;
  personHeld = null;
  if (!h.live) return;
  h.node.classList.remove("carried");
  addEventListener("click", e => { e.stopPropagation(); e.preventDefault(); }, { capture: true, once: true, signal: AbortSignal.timeout(50) });
  const { ghost } = h, r = h.node.getBoundingClientRect(), gone = () => ghost.remove();
  h.onto?.classList.remove("profile-target");
  if (h.onto && e.type !== "pointercancel") {
    const target = h.onto.getBoundingClientRect();
    const motion = play(ghost, [{ translate: ghost.style.translate, opacity: 1 }, { translate: `${target.left}px ${target.top}px`, opacity: 0 }], 180);
    if (motion) motion.finished.then(gone, gone); else gone();
    return send("profile_switch", { id: h.onto.dataset.person });
  }
  if (e.type === "pointercancel") { gone(); shownPeople = ""; return showPeople(); }
  if (h.out) {
    shownPeople = ""; showPeople();
    play(ghost, [{ opacity: 1, scale: "1" }, { opacity: 0, scale: ".85" }], 180)?.finished.finally(gone) ?? gone();
    return send("profile_drop", { id: h.node.dataset.person, ...at(e) });
  }
  play(ghost, [{ translate: ghost.style.translate }, { translate: `${r.left}px ${r.top}px` }], 160)?.finished.finally(gone) ?? gone();
  send("profile_place", { id: h.node.dataset.person, to: [...$("people").children].indexOf(h.node) });
};
addEventListener("pointerup", dropPerson);
addEventListener("pointercancel", dropPerson);
addEventListener("visibilitychange", () => { for (const node of $("people").children) node.ariaBusy = null; });

let shownButtons = "";
function showButtons() {
  const { look, profile } = state;
  followFiles();
  const key = JSON.stringify([look.buttons, profile, state.extensions]);
  if (key !== shownButtons && !carried) {
    shownButtons = key;
    $("buttons").replaceChildren(...look.buttons.flatMap(name => {
      if (name.startsWith("ext:")) return extensionButton(name);
      const [glyph, label, does] = buttons[name];
      const node = icon(glyph, name === "profile" ? tr("Profile: {0}", profile.name) : label, does);
      node.dataset.button = name;
      if (name === "profile") node.append(person(profile));
      return node;
    }));
  }
  const at = name => $("buttons").querySelector(`[data-button="${name}"]`);
  for (const name of ["history", "bookmarks", "media", "customize"]) at(name)?.classList.toggle("on", state.panel === name || name === "media" && state.playing);
  const active = state.downloads.filter(d => d.active), known = active.filter(d => d.total > 0), sum = what => known.reduce((n, d) => n + d[what], 0);
  at("downloads")?.classList.toggle("busy", !!active.length);
  at("downloads")?.classList.toggle("asks", active.some(f => f.review));
  at("downloads")?.style.setProperty("--done", known.length ? `${Math.round(sum("received") / sum("total") * 100)}%` : "100%");
  fitButtons();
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
  const r = over.getBoundingClientRect(), after = (e.clientX - r.left - r.width / 2) * WAY > 0;
  if ((after ? over.nextSibling : over) !== node && (after ? over : over.previousSibling) !== node) over[after ? "after" : "before"](node);
});
const drop = e => {
  if (!carried) return;
  const { node, live } = carried;
  carried = null;
  if (!live) return;
  node.classList.remove("carried");
  if (e.type === "pointercancel") { shownButtons = ""; return showButtons(); }
  fitButtons();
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
  for (const b of $("page-widths").children) b.ariaPressed = String(b.dataset.width === String(tools.page ?? ""));
}
for (const b of $("page-widths").children) b.onclick = () => send("page_width", { width: Number(b.dataset.width) || null });
$("tools-reload").onclick = () => send("shortcut", { name: "hard_reload" });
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
  $("store-text").textContent = store.busy ? tr("Getting the extension and checking its signature…") : store.added ? tr("You have this extension.") : tr("This extension can be added to Dust.");
  $("store-add").textContent = store.busy ? tr("One moment") : store.added ? tr("Get newest version") : tr("Add to Dust");
  $("store-add").disabled = store.busy;
}
$("store-add").onclick = () => send("store_add");

// Bookmarks bar

// Groups come first: a click opens one, goes to it, or puts it away when it is showing.
let shownKept = "", peekTimer = 0, peekEnd = 0;
const startOfNode = node => { const r = node.getBoundingClientRect(); return { x: Math.round((RTL ? r.right : r.left) * devicePixelRatio), y: Math.round((r.bottom + 4) * devicePixelRatio) }; };
function showKept() {
  const key = JSON.stringify(state.saved);
  if (key === shownKept) return;
  shownKept = key;
  // Kept between updates, so a click is never lost to a redraw.
  const old = new Map([...$("kept").children].map(n => [Number(n.dataset.group), n]));
  $("kept").replaceChildren(...state.saved.map(g => {
    const node = old.get(g.id) ?? keptGroup(g.id), name = g.name || tr("Unnamed group");
    node.dataset.color = g.color;
    node.lastChild.textContent = name;
    node.classList.toggle("open", g.open);
    node.classList.toggle("showing", g.showing);
    node.ariaExpanded = String(g.open);
    node.ariaLabel = tr("Group {0}, tabs: {1}", name, g.count);
    return node;
  }));
  $("all-groups").hidden = !state.saved.length;
}
function keptGroup(id) {
  const node = button("", () => send("kept_press", { group: id }));
  node.append(el("i"), el("span", { className: "name", dir: "auto" }));
  node.dataset.group = id;
  node.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); clearTimeout(peekTimer); send("kept_menu", { group: id, ...at(e) }); };
  node.onpointerenter = e => {
    if (e.pointerType === "touch" || e.buttons) return;
    clearTimeout(peekEnd);
    clearTimeout(peekTimer);
    peekTimer = setTimeout(() => send("kept_peek", { group: id, ...startOfNode(node) }), 380);
  };
  node.onpointerleave = () => { clearTimeout(peekTimer); peekEnd = setTimeout(send, 220, "kept_peek_end"); };
  node.onpointerdown = () => clearTimeout(peekTimer);
  return node;
}
$("all-groups").onclick = e => send("kept_list", startOfNode(e.currentTarget));

let shownBookmarks = null;
function showBookmarks() {
  $("bookmarks").hidden = !state.look.bookmarks_bar || !bookmarks.length && !state.saved.length;
  showKept();
  if (shownBookmarks === bookmarks) return;
  shownBookmarks = bookmarks;
  $("bookmark-row").replaceChildren(...bookmarks.map(({ entry, icon: image }) => {
    const node = button("", () => send("open", { url: entry.url }));
    node.append(pictureOf(image), el("span", { className: "name", dir: "auto", textContent: entry.title || entry.url }));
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
if (RTL) { $("back").textContent = BACKWARD; $("forward").textContent = ONWARD; $("all-bookmarks").textContent = ONWARD; }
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
    $("panel-title").textContent = { history: tr("History"), bookmarks: tr("Bookmarks"), media: tr("Music and video"), customize: tr("Customize Dust") }[name] ?? "";
    if (name && byMouse()) play($("panel-body"), [{ opacity: 0, transform: `translateX(${12 * WAY}px)` }, { opacity: 1, transform: "none" }], 180);
  }
  const on = state.look.buttons.includes(name);
  $("panel-pin").textContent = on ? "\uE841" : "\uE718";
  $("panel-pin").title = $("panel-pin").ariaLabel = on ? tr("Unpin from toolbar") : tr("Pin to toolbar");
  $("panel-pin").ariaPressed = String(on);
  syncPanel();
}
$("panel-pin").onclick = () => setLook(l => { l.buttons = l.buttons.includes(state.panel) ? l.buttons.filter(b => b !== state.panel) : [...l.buttons, state.panel]; });
const heading = text => el("h3", { textContent: text });
const setting = (label, ...controls) => el("div", { className: "setting" }, el("span", { textContent: label }), ...controls);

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
  return past === 0 ? tr("Today") : past === 1 ? tr("Yesterday") : day.toLocaleDateString(LOCALE, { weekday: "long", month: "long", day: "numeric", ...(day.getFullYear() === today.getFullYear() ? {} : { year: "numeric" }) });
};
/** Puts a line with the day above the first thing of each day. */
const byDay = (items, make) => { let last = ""; return items.flatMap(item => { const day = dayOf(item.at), node = make(item); if (day === last) return [node]; last = day; return [el("div", { className: "day", textContent: day }), node]; }); };
function showPanelList(kind, query, items) {
  const list = $("panel-list");
  if (!list || query !== listQuery || { history: "history", bookmarks: "favorites" }[state.panel] !== kind) return;
  const icons = new Map(bookmarks.map(b => [b.entry.url, b.icon]));
  const make = item => {
    const open = button("", () => send("open", { url: item.url }), "open");
    const small = kind === "history" ? new Date(item.at * 1000).toLocaleTimeString(LOCALE, { timeStyle: "short" }) + " · " + address(item.url.replace(/^https?:\/\/(www\.)?/, "")) : item.url.replace(/^https?:\/\/(www\.)?/, "");
    if (kind === "favorites") open.append(pictureOf(icons.get(item.url)));
    open.append(el("span", { className: "words" }, el("span", { dir: "auto", textContent: item.title || item.url }), el("small", { dir: RTL && kind === "history" ? "rtl" : "auto", textContent: small })));
    open.title = item.url;
    if (kind === "favorites") onBookmark(open, item); else open.onauxclick = e => { if (e.button === 1) send("open_behind", { url: item.url }); };
    const change = kind === "favorites" ? [icon("\uE70F", tr("Rename or change {0}", item.title), e => send("favorite_menu", { url: item.url, ...at(e) }), "quiet")] : [];
    return el("div", { className: "row" }, open, ...change, icon("\uE711", tr("Remove {0}", item.title || item.url), () => { send("remove", { kind, entry: item }); askList(kind); }, "quiet"));
  };
  list.replaceChildren(...(kind === "history" ? byDay(items, make) : items.map(make)));
  if (!items.length) list.append(el("p", { textContent: listQuery ? tr("Nothing matches.") : kind === "history" ? tr("Pages you visit appear here.") : tr("Click the star in the address bar to keep a page here.") }));
}

const panels = {
  history() {
    let last = state.address;
    syncPanel = () => { if (!state.loading && state.address !== last) { last = state.address; setTimeout(() => shownPanel === "history" && askList("history"), 300); } };
    if (state.private) return [el("p", { textContent: tr("Private windows keep no history. This is the history of your normal windows.") }), ...listPanel("history", tr("Search history"))];
    return listPanel("history", tr("Search history"), button(tr("Clear history"), () => send("clear_history"), "soft wide"));
  },
  bookmarks: () => listPanel("favorites", tr("Search bookmarks")),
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
  if (!items.length) list.append(el("div", { id: "no-media", className: "empty" }, el("span", { className: "icon", textContent: "\uEC4F" }), el("b", { textContent: tr("Nothing is playing") }), el("p", { textContent: tr("Play music or a video in any tab, and control it from here.") })));
}
function makeMedia(id) {
  const act = (action, value = 0) => send("media_action", { id, action, value });
  const control = (name, glyph, label, does) => { const b = icon(glyph, label, does); b.dataset.act = name; return b; };
  const image = el("span"), name = el("span", { className: "name" }), by = el("small");
  const seek = el("input", { type: "range", min: 0, step: 1, ariaLabel: tr("Position") }), volume = el("input", { type: "range", min: 0, max: 100, ariaLabel: tr("Volume") });
  seek.dataset.act = "seek"; volume.dataset.act = "volume";
  seek.onchange = () => { act("seek", Number(seek.value)); seek.blur(); };
  volume.oninput = () => act("volume", volume.value / 100);
  volume.onchange = () => volume.blur();
  const now = el("span"), end = el("span"), note = el("p", { textContent: tr("This site doesn't let Dust pause its sound, but you can mute the tab.") });
  const toggle = control("toggle", "\uE768", tr("Play"), () => act("toggle")), mute = control("mute", "\uE767", tr("Mute tab"), () => send("tab_action", { id, action: "mute" }));
  const float = control("float", "\uEE49", tr("Float the video above everything"), () => act("float"));
  const back = control("back", "\uED3C", tr("Back 10 seconds"), () => act("skip", -10)), forward = control("forward", "\uED3D", tr("Forward 10 seconds"), () => act("skip", 10));
  const times = el("div", { className: "times" }, now, end), loud = el("div", { className: "volume" }, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE993" }), volume);
  const node = el("section", { className: "media" }, el("div", { className: "what" }, image, el("div", { className: "words" }, name, by), icon("\uE8A7", tr("Go to this tab"), () => send("go_to_tab", { id }))),
    seek, times, el("div", { className: "controls" }, float, back, toggle, forward, mute), loud, note);
  return { node, show({ tab, icon: shown, muted, media }) {
    image.replaceChildren(pictureOf(shown));
    name.textContent = media?.title || tab; name.title = name.textContent;
    by.textContent = media?.artist || (media ? tab : "");
    for (const part of [toggle, loud]) part.hidden = !media;
    for (const part of [seek, times, back, forward]) part.hidden = !media?.length;
    float.hidden = !media?.picture;
    note.hidden = !!media;
    mute.textContent = muted ? "\uE74F" : "\uE767"; mute.ariaLabel = mute.title = muted ? tr("Unmute tab") : tr("Mute tab");
    if (!media) return;
    toggle.textContent = media.paused ? "\uE768" : "\uE769"; toggle.ariaLabel = toggle.title = media.paused ? tr("Play") : tr("Pause");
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
const PART_NAMES = { strip: tr("Row of tabs"), bar: tr("Toolbar and panels"), field: tr("Address box and fields"), page: tr("Dust's own pages"), text: tr("Text"), accent: tr("Buttons and highlights"), line: tr("Thin lines"), mote: tr("Dust in the air") };
const BUTTON_NAMES = { extensions: tr("Extensions"), private: tr("Private window"), history: tr("History"), bookmarks: tr("Bookmarks"), copy_link: tr("Copy link"), devtools: tr("Developer tools"), media: tr("Music and video"), downloads: tr("Downloads"), find: tr("Find in page"), print: tr("Print"), focus: tr("Focus mode"), customize: tr("Customize"), profile: tr("Profile") };

function customize() {
  const syncs = [];
  /** A control, and how it follows the look when something else changes it. */
  const follow = (node, sync) => { syncs.push(() => { if (document.activeElement !== node || node.type === "checkbox") sync(node); }); return node; };
  const segments = (label, options, now, choose) => { const node = segmented(label, options, choose); syncs.push(() => node.mark(now())); return node; };
  const range = (label, max, now, choose) => setting(label, follow(el("input", { type: "range", min: 0, max, ariaLabel: label, oninput: e => choose(Number(e.target.value)) }), n => { n.value = now(); }));
  const flip = (label, now, choose) => setting(label, follow(toggle(label, now(), e => choose(e.target.checked)), n => { n.checked = now(); }));
  const lookFlip = (label, name) => flip(label, () => state.look[name], on => setLook(l => { l[name] = on; }));
  const mode = () => state.dark ? "dark" : "light";
  const swatch = (label, one, two, onclick) => { const b = button("", onclick, "swatch"); b.title = b.ariaLabel = label; b.style.setProperty("--one", one); b.style.setProperty("--two", two); return b; };

  const swatches = state.settings.swatches.map(([name, color]) => {
    const b = swatch(tr(name), color || "#1d6478", color ? `color-mix(in srgb, ${color} 25%, white)` : "#e7e4e0", () => setLook(l => { l.style.color = color || null; }));
    syncs.push(() => { b.ariaPressed = String((state.look.style.color ?? "") === color); });
    return b;
  });
  const anyColor = follow(el("input", { type: "color", ariaLabel: tr("Any color"), oninput: e => setLook(l => { l.style.color = e.target.value; }) }), n => { n.value = state.look.style.color ?? state.colors.accent; });

  const which = heading("");
  syncs.push(() => { which.textContent = state.dark ? tr("Every part, dark look") : tr("Every part, light look"); });
  const parts = Object.entries(PART_NAMES).map(([part, label]) => {
    const input = follow(el("input", { type: "color", ariaLabel: label, oninput: e => setLook(l => { l.style[mode()][part] = e.target.value; }) }), n => { n.value = state.look.style[mode()][part] ?? state.colors[part === "text" ? "page-text" : part]; });
    input.dataset.part = part;
    const undo = icon("\uE7A7", tr("{0~}: back to normal", label), () => setLook(l => { delete l.style[mode()][part]; }));
    syncs.push(() => { undo.disabled = !(part in state.look.style[mode()]); });
    return setting(label, undo, input);
  });

  const font = follow(pickOne(tr("Letters"), Object.entries(FONTS).map(([value, [name]]) => [value, name]), v => { setLook(l => { l.style.font = v; }); font.blur(); }), n => { n.value = state.look.style.font; });

  const list = el("div");
  let shownList = "";
  syncs.push(() => {
    const { buttons: on } = state.look, key = on.join();
    if (key === shownList) return;
    shownList = key;
    const focused = document.activeElement?.dataset?.key;
    const move = (name, by) => setLook(l => { const i = l.buttons.indexOf(name); l.buttons.splice(i + by, 0, ...l.buttons.splice(i, 1)); });
    list.replaceChildren(...[...on, ...state.settings.buttons.filter(b => !on.includes(b))].map((name, i) => {
      const label = BUTTON_NAMES[name] ?? state.extensions.find(x => name === `ext:${x.id}`)?.name ?? tr("Extension"), shown = on.includes(name);
      const box = toggle(label, shown, e => setLook(l => { if (e.target.checked) l.buttons.push(name); else l.buttons = l.buttons.filter(b => b !== name); }));
      box.dataset.toggle = name; box.dataset.key = `${name} on`;
      const left = icon("\uE70E", tr("Move {0~} to the left", label), () => move(name, -1)), right = icon("\uE70D", tr("Move {0~} to the right", label), () => move(name, 1));
      left.dataset.key = `${name} left`; right.dataset.key = `${name} right`;
      left.disabled = i === 0; right.disabled = i === on.length - 1;
      return setting(label, ...(shown ? [left, right] : []), box);
    }));
    if (focused) list.querySelector(`[data-key="${focused}"]`)?.focus();
  });

  const file = el("input", { type: "file", accept: "image/*", hidden: true });
  file.onchange = async () => {
    try { send("set_background", { picture: await shrink(file.files[0]) }); }
    catch { problem.textContent = tr("This picture couldn't be read. Try a JPG, PNG or WebP file."); }
    file.value = "";
  };
  const problem = el("p"), noPicture = button(tr("Remove picture"), () => send("set_background", { picture: null }), "soft wide");
  const dim = range(tr("Darken the picture"), 90, () => state.look.dim, v => setLook(l => { l.dim = v; }));
  syncs.push(() => { noPicture.hidden = !state.look.picture; });

  const name = el("input", { id: "theme-name", className: "box", placeholder: tr("Name of your theme"), ariaLabel: tr("Name of your theme"), maxLength: 40 });
  const save = button(tr("Save"), () => {
    const title = name.value.trim() || tr("My theme {0}", state.look.saved.length + 1);
    setLook(l => { l.saved = [...l.saved.filter(s => s.name !== title), { name: title, style: l.style }]; });
    name.value = "";
  }, "primary");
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
      use.append(dot, el("span", { className: "words", textContent: same(s.style, state.look.style) ? tr("{0} (in use)", s.name) : s.name }));
      return el("div", { className: "row" }, use, icon("\uE711", tr("Delete {0}", s.name), () => setLook(l => { l.saved = l.saved.filter(x => x.name !== s.name); }), "quiet"));
    }));
  });

  // The backgrounds: what Dust paints, the person's own picture, and none.
  const sceneTile = (name, label, picture, onclick) => {
    const b = button("", onclick, "scene");
    b.dataset.scene = name;
    b.title = label;
    if (picture) b.append(el("img", { src: picture, alt: "" }));
    b.append(el("span", { textContent: label }));
    return b;
  };
  const scenes = el("div", { className: "scenes" }), own = sceneTile("", tr("Your picture"), "data:,", () => setLook(l => { l.scene = ""; }));
  const chosen = () => state.look.scene || (state.look.picture ? "" : "plain");
  let filled = false;
  const fill = () => {
    if (filled) return;
    filled = true;
    const pictures = samplesOf();
    scenes.append(sceneTile("plain", tr("Only dust"), null, () => setLook(l => { l.scene = "plain"; })), ...Object.entries(SCENES).map(([name, [label]], i) => sceneTile(name, label, pictures[i], () => setLook(l => { l.scene = name; }))), own);
  };
  syncs.push(() => {
    own.hidden = !state.look.picture;
    if (state.look.picture && !state.private && filled) { if (ownPicture) own.querySelector("img").src = ownPicture; else send("background"); }
    for (const b of scenes.children) b.ariaPressed = String(b.dataset.scene === chosen());
  });
  const motes = lookFlip(tr("Dust in the air"), "motes");
  syncs.push(() => { dim.hidden = chosen() === "plain"; motes.hidden = chosen() !== "plain"; });

  const every = el("details", { className: "every" }, el("summary", { textContent: tr("Color every part yourself") }), which, ...parts, el("p", { textContent: tr("Text that would be hard to read gets a clearer color.") }));
  const tabs = {
    colors: [tr("Colors"), [segments(tr("Light or dark"), [["Light", tr("Light")], ["Dark", tr("Dark")], ["System", tr("Windows")]], () => state.settings.theme, theme => send("set_theme", { theme })),
      heading(tr("Color")), el("div", { className: "swatches" }, ...swatches), setting(tr("Any color you like"), anyColor), every,
      heading(tr("Shape and letters")), range(tr("Round corners"), 20, () => state.look.style.corners, v => setLook(l => { l.style.corners = v; })), setting(tr("Letters"), font),
      heading(tr("My themes")), saved, el("div", { className: "keep" }, name, save), button(tr("Back to Dust's own look"), () => setLook(l => { l.style = structuredClone(PLAIN); }), "soft wide")]],
    background: [tr("Background"), [scenes, button(tr("Choose your own picture"), () => file.click(), "soft wide"), file, problem, noPicture, dim, motes]],
    toolbar: [tr("Toolbar"), [segments(tr("Space"), [["compact", tr("Compact")], ["normal", tr("Normal")], ["roomy", tr("Roomy")]], () => state.look.density, d => setLook(l => { l.density = d; })),
      lookFlip(tr("Bookmarks bar"), "bookmarks_bar"), lookFlip(tr("Address on the left"), "address_left"), lookFlip(tr("Full address"), "full_address"), heading(tr("Buttons")), list]],
    home: [tr("Homepage"), [lookFlip(tr("Clock and date"), "clock"), lookFlip(tr("Bookmarks"), "home_bookmarks"), flip(tr("Frequently visited sites"), () => state.settings.frequent, on => send("set_frequent", { on }))]],
  };
  const sheets = Object.entries(tabs).map(([id, [title, nodes]]) => { const node = el("div", { className: "sheet-part", role: "tabpanel", ariaLabel: title }, ...nodes); node.dataset.sheet = id; return node; });
  const bar = el("div", { className: "part-tabs marks", role: "tablist" }, ...Object.entries(tabs).map(([id, [title]]) => { const b = button(title, () => turnTo(id)); b.role = "tab"; b.dataset.tab = id; return b; }));
  bar.onkeydown = e => {
    const by = { ArrowRight: WAY, ArrowLeft: -WAY }[e.key];
    if (!by) return;
    const all = [...bar.children], next = all[(all.indexOf(document.activeElement) + by + all.length) % all.length];
    next.click();
    next.focus();
  };
  const turnTo = id => {
    customTab = id;
    for (const b of bar.children) { b.ariaSelected = String(b.dataset.tab === id); b.tabIndex = b.dataset.tab === id ? 0 : -1; }
    for (const sheet of sheets) sheet.hidden = sheet.dataset.sheet !== id;
    if (id === "background") { fill(); syncPanel(); }
  };
  syncPanel = () => syncs.forEach(sync => sync());
  turnTo(customTab);
  return [...(state.private ? [el("p", { textContent: tr("Private windows keep their own colors. Your choices show in normal windows.") })] : []), bar, ...sheets];
}
let customTab = "colors";
/** A picture small enough to keep, and big enough for any screen. */
async function shrink(file) {
  const picture = await createImageBitmap(file), scale = Math.min(1, 2560 / Math.max(picture.width, picture.height));
  const canvas = el("canvas", { width: Math.round(picture.width * scale), height: Math.round(picture.height * scale) });
  canvas.getContext("2d").drawImage(picture, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", 0.86);
}

// Downloads

const fileNodes = new Map();
let fileQuery = "", shownFiles = "";
views.downloads = () => {
  fileQuery = shownFiles = ""; fileNodes.clear();
  const search = el("input", { id: "file-search", className: "box", placeholder: tr("Search downloads"), ariaLabel: tr("Search downloads"), spellcheck: false });
  search.oninput = () => { fileQuery = search.value; shownFiles = ""; showFiles(); };
  const sheet = page(tr("Downloads"), search, el("div", { id: "files" }));
  sheet.classList.add("wider");
  sheet.querySelector(".head").lastChild.before(button(tr("Open folder"), () => send("downloads_folder")), button(tr("Clear list"), () => send("downloads_clear")));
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
    if (!files.length) list.append(el("div", { className: "empty" }, el("span", { className: "icon", textContent: words.length ? "\uE721" : "\uE896" }), el("b", { textContent: words.length ? tr("Nothing matches") : tr("No downloads yet") }),
      el("p", { textContent: words.length ? tr("Try another part of the file's name, or the site it came from.") : state.private ? tr("Files you download in this private window are listed here until you close it. The files themselves stay.") : tr("Files you download are listed here, with buttons to open them or find them again.") })));
  }
}
function makeFile(id) {
  const type = el("span", { className: "type icon", ariaHidden: "true" }), name = el("div", { className: "name", dir: "auto" }), about = el("div", { className: "about" }), bar = el("progress"), does = el("div", { className: "does" });
  const node = el("section", { className: "file" }, type, el("div", {}, name, about, bar), does);
  let shown = "";
  return { node, show(f) {
    const [glyph, color] = fileKind(f.name);
    type.textContent = glyph; node.dataset.color = color;
    name.textContent = f.name; name.title = f.name;
    about.textContent = fileAbout(f);
    bar.hidden = !f.active;
    if (f.total > 0) { bar.max = f.total; bar.value = f.received; } else bar.removeAttribute("value");
    node.classList.toggle("gone", f.missing);
    node.classList.toggle("bad", !f.active && !f.done && f.status !== tr("Canceled"));
    const key = [f.active, f.paused, f.done, f.review, f.missing].join();
    if (key === shown) return;
    shown = key;
    const say = cmd => () => send(cmd, { id });
    does.replaceChildren(...[
      f.review && button(tr("Keep"), () => send("download_keep", { id, keep: true }), "primary"),
      f.review && button(tr("Discard"), () => send("download_keep", { id, keep: false })),
      f.active && !f.review && icon(f.paused ? "\uE768" : "\uE769", f.paused ? tr("Continue") : tr("Pause"), say("download_pause")),
      f.active && !f.review && button(tr("Cancel"), say("download_cancel")),
      f.done && !f.missing && button(tr("Open"), say("download_open")),
      f.done && !f.missing && icon("\uE838", tr("Show in folder"), say("download_show")),
      !f.active && icon("\uE711", tr("Remove from this list. The file stays."), say("download_remove")),
    ].filter(Boolean));
  } };
}

// Extensions

/** Where an extension may work: everywhere it asked for, or only on some sites. */
let choosingSites = "";
function sitesOf(x) {
  const only = x.sites.length > 0 || choosingSites === x.id, set = sites => { choosingSites = ""; send("extension_sites", { id: x.id, sites }); };
  const choice = segmented(tr("Where it works"), [[false, tr("Every site it asked for")], [true, tr("Only these sites")]], value => { if (value === only) return; if (!value && x.sites.length) return set([]); choosingSites = value ? x.id : ""; shownView = ""; showView(); document.querySelector(`[data-sites="${x.id}"] input`)?.focus(); }).mark(only);
  const node = el("div", { className: "works-on" }, el("b", { textContent: tr("Where it works") }), choice);
  node.dataset.sites = x.id;
  if (!only) return node;
  const box = el("input", { className: "box", placeholder: tr("Address of a site"), ariaLabel: tr("Address of a site"), autocomplete: "off", spellcheck: false, dir: "ltr" });
  const form = el("form", { className: "add-site" }, box, el("button", { type: "submit", textContent: tr("Add") }));
  form.onsubmit = e => { e.preventDefault(); if (box.value.trim()) set([...x.sites, box.value]); };
  node.append(el("div", { className: "chips" }, ...x.sites.map(s => { const b = button("", () => set(x.sites.filter(o => o !== s)), "rule"); b.append(s, el("span", { className: "icon", textContent: "\uE711" })); b.title = b.ariaLabel = tr("Take away {0}", s); return b; })), form);
  if (x.blocks) node.append(el("small", { textContent: tr("What it blocks with the engine's own rules is blocked everywhere all the same.") }));
  return node;
}
views.extensions = () => {
  const add = [button(tr("Open Chrome's store"), () => send("open_store"), "primary"), button(tr("Add from file"), () => send("extension_add", { folder: false })), button(tr("Add from folder"), () => send("extension_add", { folder: true }))];
  const cards = state.extensions.map(x => {
    const say = (cmd, more = {}) => () => send(cmd, { id: x.id, ...more });
    const actions = el("div", { className: "actions" }, ...[x.on && x.popup && button(tr("Open"), say("extension_open", { page: "popup" })), x.on && x.options && button(tr("Options"), say("extension_open", { page: "options" })), x.store && button(state.updating === x.id ? tr("Checking…") : tr("Update"), say("extension_update")), button(tr("Remove"), say("extension_remove"))].filter(Boolean));
    return el("section", { className: "card item" }, el("div", {}, el("h2", { textContent: x.name }), el("p", { textContent: [tr("Version {0}", x.version), x.about].filter(Boolean).join(". ") })),
      toggle(tr("{0} is on", x.name), x.on, e => send("extension_on", { id: x.id, on: e.target.checked })), ...(x.powers.length ? [el("ul", {}, ...x.powers.map(p => el("li", { textContent: p })))] : []), ...(x.reaches ? [sitesOf(x)] : []), actions);
  });
  cards.forEach((card, i) => {
    const name = `ext:${state.extensions[i].id}`, shown = state.look.buttons.includes(name);
    card.querySelector(".actions").prepend(button(shown ? tr("Hide from the toolbar") : tr("Show in the toolbar"), () => { send("pin_button", { name, on: !shown }); shownView = ""; }));
  });
  const none = el("div", { className: "empty" }, el("span", { className: "icon", textContent: "\uEA86" }), el("b", { textContent: tr("No extensions yet") }), el("p", { textContent: tr("Extensions add things to Dust, such as blocking ads or checking your spelling.") }));
  return page(tr("Extensions"), el("p", { textContent: tr("Open Chrome's store, choose an extension and press Add to Dust. Dust checks the maker's signature and tells you what the extension can do before it is added. Some need Chrome itself and won't fully work. They never run in private windows.") }),
    el("div", { className: "actions" }, ...add), el("div", { className: "sheet-gap" }), ...(cards.length ? cards : [none]));
};

// Profiles

const dots = (now, choose) => {
  const all = COLORS.map(c => { const b = button("", () => { all.forEach(x => { x.ariaPressed = String(x === b); }); choose(c); }); b.dataset.color = c; b.title = b.ariaLabel = tr("Color {0~}", c); b.ariaPressed = String(c === now); return b; });
  return el("div", { className: "dots" }, ...all);
};
// Which card is being changed. "new" is the last one.
let editingPerson = "";
const editPerson = id => { editingPerson = id; $("view").replaceChildren(views.profiles()); (document.querySelector(".people .editing input") ?? document.querySelector(`.people [data-person="${CSS.escape(lastPerson)}"] .pencil`))?.focus(); lastPerson = id; };
let lastPerson = "";
const newPerson = () => { if (editingPerson !== "new") editPerson("new"); };
views.profiles = () => {
  const cards = state.profiles.map(p => {
    const mine = p.id === state.profile.id, starts = p.id === state.start;
    if (editingPerson !== p.id) {
      const open = button("", () => { if (!mine) send("profile_switch", { id: p.id }); }, "open");
      open.append(person(p), el("b", { textContent: p.name }), el("small", { textContent: [mine && tr("You are here"), starts && tr("Opens with Dust")].filter(Boolean).join(" \u00b7 ") || tr("Open") }));
      open.title = mine ? "" : p.name;
      const pencil = icon("\uE70F", tr("Edit {0}", p.name), () => editPerson(p.id));
      pencil.classList.add("pencil");
      const node = el("section", { className: `card who${mine ? " mine" : ""}` }, open, pencil);
      node.dataset.person = p.id;
      node.dataset.color = p.color;
      return node;
    }
    const name = el("input", { className: "box", value: p.name, ariaLabel: tr("Name of the profile"), maxLength: 40 });
    let color = p.color;
    const face = person(p), done = () => { if (name.value.trim() && (name.value !== p.name || color !== p.color)) send("profile_edit", { id: p.id, name: name.value, color }); lastPerson = p.id; editPerson(""); };
    name.onkeydown = e => { if (e.key === "Enter") done(); if (e.key === "Escape") { e.stopPropagation(); lastPerson = p.id; editPerson(""); } };
    name.oninput = () => { face.textContent = [...name.value.trim()][0]?.toUpperCase() ?? "?"; };
    const node = el("section", { className: "card editing" }, face, name, dots(p.color, c => { color = c; face.dataset.color = c; }),
      setting(tr("Open Dust with this one"), toggle(tr("Open Dust with this one"), starts, e => { if (e.target.checked) send("profile_start", { id: p.id }); else e.target.checked = true; })),
      el("div", { className: "more" }, button(tr("Put on the desktop"), () => send("profile_shortcut", { id: p.id })), ...(mine ? [button(tr("Its colors and look"), () => openPanel("customize")), button(tr("Its keyboard shortcuts"), () => send("shortcut", { name: "help" }))] : []),
        ...(mine || p.id === "first" ? [] : [button(tr("Delete"), () => send("profile_delete", { id: p.id }), "danger")])),
      button(tr("Save"), done, "primary"));
    node.dataset.person = p.id;
    return node;
  });
  let last;
  if (editingPerson === "new") {
    let color = COLORS[1 + state.profiles.length % 7];
    const name = el("input", { id: "profile-name", className: "box", placeholder: tr("Name, such as Work"), ariaLabel: tr("Name of the new profile"), maxLength: 40 }), face = person({ name: "+", color });
    const create = () => { editingPerson = ""; send("profile_add", { name: name.value, color, open: true }); editPerson(""); };
    name.onkeydown = e => { if (e.key === "Enter") create(); if (e.key === "Escape") { e.stopPropagation(); editPerson(""); } };
    name.oninput = () => { face.textContent = [...name.value.trim()][0]?.toUpperCase() ?? "+"; };
    last = el("section", { className: "card editing" }, face, name, dots(color, c => { color = c; face.dataset.color = c; }), el("div", { className: "actions" }, button(tr("Cancel"), () => editPerson("")), button(tr("Create and open"), create, "primary")));
  } else {
    const add = button("", newPerson, "open");
    add.id = "add-person";
    add.append(el("span", { className: "person soft icon", textContent: "\uE710" }), el("b", { textContent: tr("New profile") }), el("small", { textContent: tr("For work, school or family") }));
    last = el("section", { className: "card who add" }, add);
  }
  const sheet = page(tr("Profiles"), el("p", { className: "lead", textContent: tr("Each has its own bookmarks, passwords, look and shortcuts, and stays on this computer.") }), el("div", { className: "people" }, ...cards, last));
  sheet.classList.add("wider");
  if (state.profiles.length > 1 && !state.private) sheet.append(copyCard());
  return sheet;
};

/** Things from another profile, each only when it is wanted. What proves who someone is stays where it is. */
function copyCard() {
  const others = state.profiles.filter(p => p.id !== state.profile.id);
  const from = pickOne(tr("Copy from"), others.map(p => [p.id, p.name]), () => {});
  const parts = [["background", tr("Background")], ["themes", tr("Colors and themes")], ["appearance", tr("Toolbar and layout")], ["sites", tr("Sites on the homepage")], ["shortcuts", tr("Keyboard shortcuts")], ["preferences", tr("Preferences, such as language and focus")], ["settings", tr("Settings for search, downloads and privacy")]];
  const boxes = parts.map(([value, label]) => tick(label, { value }));
  const go = button(tr("Copy to this profile"), () => send("profile_copy", { from: from.value, parts: boxes.map(b => b[0]).filter(b => b.checked).map(b => b.value) }), "primary");
  go.id = "copy-go";
  go.disabled = true;
  boxes.forEach(([box]) => { box.onchange = () => { go.disabled = !boxes.some(b => b[0].checked); }; });
  return el("section", { className: "card copy", id: "copy-card" }, el("h2", { textContent: tr("Bring something from another profile") }), from, el("div", { className: "copy-parts" }, ...boxes.map(b => b[1])),
    el("p", { textContent: tr("Passwords, cookies, sign-ins, history and bookmarks are never copied.") }), go);
}

send("ready");
