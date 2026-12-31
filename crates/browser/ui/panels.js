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
  assistant: ["\uF4A5", tr("Assistant"), () => { const a = state.settings.assistant; if (a.on && a.beside && state.panel !== "assistant") assist("beside"); else send("panel", { name: "assistant" }); }],
  tasks: ["\uE9D9", tr("Task manager (Shift+Esc)"), () => send("panel", { name: "tasks" })],
  time: ["\uE823", tr("Screen time"), () => send("show_view", { name: "time" })],
  profile: ["", tr("Profile"), e => send("profile_menu", below(e.currentTarget))],
};
// Some buttons only mean something at times, and are only there then.
const LINGER = 10 * 60 * 1000;
let heardAt = -LINGER, knownFiles = null;
// Private windows belong to no profile, and extensions never run there.
const OF_A_PROFILE = ["profile", "history", "bookmarks", "extensions", "time", "private"];
const isNeeded = name => !(state.private && (OF_A_PROFILE.includes(name) || name.startsWith("ext:"))) && (({
  // The row of profiles above has it already.
  profile: () => $("people").hidden,
  extensions: () => state.extensions.length > 0,
  media: () => state.playing || state.panel === "media" || performance.now() - heardAt < LINGER,
  downloads: () => state.view === "downloads" || state.downloads.some(f => f.active || performance.now() - (knownFiles?.get(f.id) ?? -LINGER) < LINGER),
})[name]?.() ?? true);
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
const LEAST = ["time", "tasks", "print", "customize", "copy_link", "find", "devtools", "focus", "media", "private", "history", "bookmarks"];
function fitButtons() {
  if (!state || carried?.live) return;
  const all = [...$("buttons").children], width = innerWidth, rank = b => { const at = LEAST.indexOf(b.dataset.button); return at >= 0 ? at : { downloads: 98, extensions: 97 }[b.dataset.button] ?? (b.dataset.button.startsWith("ext:") ? 96 : 50); };
  const wanted = all.filter(b => isNeeded(b.dataset.button));
  const address = Math.max(230, Math.min(width * .46, 760)), left = [...$("back").parentNode.children].reduce((n, b) => n + (b.offsetWidth ? b.offsetWidth + 2 : 0), 0);
  const room = Math.floor((width - 40 - left - address - 34) / 34);
  const fits = wanted.length <= room ? wanted : [...wanted].sort((a, b) => rank(b) - rank(a)).slice(0, Math.max(0, room - 1));
  for (const b of all) b.hidden = !fits.includes(b);
  // Extensions stand apart from Dust's own buttons, with the one for all of them at their end.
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

// A profile takes a moment to start, so it begins when the mouse comes to rest on it.
let warming;
const warm = id => { clearTimeout(warming); warming = setTimeout(() => send("profile_warm", { id }), 80); };

/** Puts a profile on the desktop, with a sign in its color. */
async function profileShortcut(id) {
  const p = state.profiles.find(p => p.id === id);
  if (!p) return;
  const face = person(p);
  face.hidden = true; document.body.append(face);
  const { backgroundColor: color, color: ink } = getComputedStyle(face); face.remove();
  const pictures = [256, 64, 48, 32, 16].map(size => {
    const canvas = el("canvas", { width: size, height: size }), c = canvas.getContext("2d");
    c.fillStyle = color; c.beginPath(); c.roundRect(size * .04, size * .04, size * .92, size * .92, size * .24); c.fill();
    c.fillStyle = ink; c.textAlign = "center"; c.textBaseline = "alphabetic"; c.font = `600 ${size * .58}px "Segoe UI Variable Display", "Segoe UI", sans-serif`;
    const letter = face.textContent, box = c.measureText(letter);
    c.fillText(letter, size / 2, size / 2 + (box.actualBoundingBoxAscent - box.actualBoundingBoxDescent) / 2);
    return canvas.toDataURL("image/png");
  });
  send("profile_shortcut", { id, pictures });
}

// Every profile, before the tabs. Another one takes the place of this window.
let shownPeople = "";
function showPeople() {
  // One that has a window of its own is only shown there.
  const { profile } = state, everyone = state.profiles, profiles = everyone.filter(p => state.row.includes(p.id));
  // It is there to choose between them. A window with only one shows it at the end of the toolbar, whichever profile it is.
  $("people").hidden = everyone.length < 2 || state.private || !!state.focus || !state.look.people_row || profiles.length < 2;
  const key = JSON.stringify([profiles, profile]);
  if (key === shownPeople || personHeld?.live) return;
  shownPeople = key;
  clearTimeout(guestTimer);
  $("people").classList.toggle("many", profiles.length > 3);
  $("people").replaceChildren(...profiles.map((p, i) => {
    const nth = everyone.indexOf(p);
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
    node.title = mine ? tr("Profile: {0}", p.name) : nth < 9 ? `${p.name} (Alt+${nth + 1})` : p.name;
    if (!mine) node.onpointerenter = () => warm(p.id);
    node.onauxclick = e => { if (e.button === 1) { e.preventDefault(); send("profile_close", { id: p.id }); } };
    node.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); send("person_menu", { id: p.id, ...at(e) }); };
    node.onkeydown = e => {
      if (!e.shiftKey || !["ArrowLeft", "ArrowRight"].includes(e.key)) return;
      e.preventDefault();
      const to = i + (e.key === "ArrowRight" ? 1 : -1) * WAY;
      if (to >= 0 && to < profiles.length) { send("profile_place", { id: p.id, to: everyone.indexOf(profiles[to]) }); setTimeout(() => $("people").children[to]?.focus(), 120); }
    };
    return node;
  }));
  // The one that was held over this row has joined it.
  const come = guest && $("people").querySelector(`[data-person="${CSS.escape(guest)}"]`);
  if (come) { guest = null; come.classList.add("joined"); play(come, [{ transform: "scale(1.1)" }, { transform: "none" }], 240); setTimeout(() => come.classList.remove("joined"), 700); }
  // Still held over the row while something else in it changed.
  else if (guest && $("strip").classList.contains("guest")) $("people").append(guestNode);
}
/** The window of another profile is held over this row: its place opens already, and closes again when it leaves. */
let guest = null, guestNode = null, guestTimer = 0;
function showGuest({ near, person: p }) {
  const row = $("people"), slide = by => { if (!sideways) for (const id of ["tab-list", "tabs", "new-tab"]) play($(id), [{ transform: `translateX(${by * WAY}px)` }, { transform: "none" }], 200); };
  $("strip").classList.toggle("guest", near);
  clearTimeout(guestTimer);
  const there = $("person-guest");
  const away = () => { guest = null; if (!$("person-guest")) return; const by = $("person-guest").offsetWidth + 3; $("person-guest").remove(); slide(by); };
  // Let go here it joins in a moment, and keeps its place until then.
  if (!near) { guestTimer = setTimeout(away, 350); return; }
  if (!p || there || row.querySelector(`[data-person="${CSS.escape(p.id)}"]`)) return;
  const node = el("div", { id: "person-guest", ariaHidden: "true" }, person(p), el("span", { className: "name", dir: "auto", textContent: p.name }));
  node.dataset.color = p.color;
  guest = p.id;
  guestNode = node;
  row.append(node);
  slide(-node.offsetWidth - 3);
  play(node, [{ opacity: 0, transform: `translateX(${18 * WAY}px) scale(.9)` }, { opacity: 1, transform: "none" }], 200);
}
// A profile is carried to another place in the row, or out of it to get a window of its own.
let personHeld = null;
$("people").addEventListener("pointerdown", e => {
  const node = e.target.closest("[data-person]");
  if (node && e.button === 0) personHeld = { node, id: e.pointerId, x: e.clientX, y: e.clientY, live: false, out: false };
});
addEventListener("pointermove", e => {
  const h = personHeld;
  if (!h || e.pointerId !== h.id) return;
  if (!h.live) {
    if (Math.hypot(e.clientX - h.x, e.clientY - h.y) < 6) return;
    // Alone in its row there is nowhere else to put it, so the whole window comes along.
    if ($("people").children.length === 1) { personHeld = null; return send("profile_carry", at({ clientX: h.x, clientY: h.y })); }
    h.live = true;
    h.node.setPointerCapture(e.pointerId);
    h.node.classList.add("carried");
    h.ghost = h.node.cloneNode(true);
    h.ghost.id = "person-ghost";
    document.body.append(h.ghost);
  }
  const row = $("people"), r = row.getBoundingClientRect(), out = e.clientY > r.bottom + 26 || e.clientY < r.top - 26 || e.clientX < r.left - 60 || e.clientX > r.right + 60;
  if (out !== h.out) { h.out = out; h.ghost.classList.toggle("out", out); if (!out) send("profile_over", { id: h.node.dataset.person, at: null }); }
  if (out && !h.asked) h.asked = requestAnimationFrame(() => { h.asked = 0; if (personHeld === h && h.out) { const { x, y } = at(h.last); send("profile_over", { id: h.node.dataset.person, at: [x, y] }); } });
  h.last = e;
  h.ghost.style.translate = `${e.clientX - 18}px ${e.clientY - 14}px`;
  if (out) return;
  const over = [...row.children].find(b => { const q = b.getBoundingClientRect(); return b !== h.node && e.clientX >= q.left && e.clientX < q.right; });
  if (!over) return;
  const q = over.getBoundingClientRect(), after = (e.clientX - q.left - q.width / 2) * WAY > 0;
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
  if (e.type === "pointercancel") { gone(); send("profile_over", { id: h.node.dataset.person, at: null }); shownPeople = ""; return showPeople(); }
  if (h.out) {
    shownPeople = ""; showPeople();
    play(ghost, [{ opacity: 1, scale: "1" }, { opacity: 0, scale: "1.6" }], 200)?.finished.finally(gone) ?? gone();
    return send("profile_tear", { id: h.node.dataset.person, ...at(e) });
  }
  play(ghost, [{ translate: ghost.style.translate }, { translate: `${r.left}px ${r.top}px` }], 160)?.finished.finally(gone) ?? gone();
  // Its place among all of them, also those that are not in this row.
  const rest = state.profiles.map(p => p.id).filter(id => id !== h.node.dataset.person), { previousSibling: left, nextSibling: right } = h.node;
  send("profile_place", { id: h.node.dataset.person, to: left ? rest.indexOf(left.dataset.person) + 1 : right ? rest.indexOf(right.dataset.person) : 0 });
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
    // Extensions hang together, just before the button for all of them.
    const pinned = look.buttons.filter(n => n.startsWith("ext:")), others = look.buttons.filter(n => !n.startsWith("ext:")), end = others.indexOf("extensions");
    const place = end >= 0 ? end : pinned.length ? look.buttons.indexOf(pinned[0]) : 0;
    $("buttons").replaceChildren(...others.toSpliced(place, 0, ...pinned).flatMap(name => {
      if (name.startsWith("ext:")) return extensionButton(name);
      const [glyph, label, does] = buttons[name];
      const node = icon(glyph, name === "profile" ? tr("Profile: {0}", profile.name) : label, does);
      node.dataset.button = name;
      // Whichever one the button opens, the others are behind the other mouse button.
      if (name === "assistant") node.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); openPanel("assistant"); };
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
  const node = icon("", x.name, () => { const r = node.getBoundingClientRect(); send("extension_open", { id, page: x.popup || !x.options ? "popup" : "options", x: Math.round(r.right * devicePixelRatio), y: Math.round(r.bottom * devicePixelRatio) }); });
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
  // Drawn again with the next news, as extensions go back to each other.
  shownButtons = "";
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
  $("bookmarks").hidden = state.private || !state.look.bookmarks_bar || !bookmarks.length && !state.saved.length;
  showKept();
  if (shownBookmarks === bookmarks) return;
  shownBookmarks = bookmarks;
  const folders = [...new Set(bookmarks.map(b => b.entry.folder?.split(" / ")[0]).filter(Boolean))].slice(0, 20);
  $("bookmark-row").replaceChildren(...bookmarks.filter(b => !b.entry.folder).slice(0, 60).map(({ entry, icon: image }) => {
    const node = button("", () => send("open", { url: entry.url }));
    node.append(pictureOf(image), el("span", { className: "name", dir: "auto", textContent: entry.title || entry.url }));
    node.title = `${entry.title}\n${entry.url}`;
    onBookmark(node, entry);
    return node;
  }), ...folders.map(name => {
    // The panel opens with this folder unfolded.
    const node = button("", () => { openFolders.add(name); if (state.panel === "bookmarks") askList("favorites"); else send("panel", { name: "bookmarks" }); });
    node.className = "folder";
    node.append(el("span", { className: "icon", ariaHidden: "true", textContent: "\uE8B7" }), el("span", { className: "name", dir: "auto", textContent: name }));
    return node;
  }));
  if (state.panel === "bookmarks") askList("favorites");
}
/** Folders that came with bookmarks from another browser. Those that were opened stay open. */
const openFolders = new Set();
function inFolders(items, make, all) {
  const loose = items.filter(i => !i.folder), folders = new Map();
  for (const i of items) if (i.folder) { if (!folders.has(i.folder)) folders.set(i.folder, []); folders.get(i.folder).push(i); }
  return [...(loose.length ? [make(loose)] : []), ...[...folders].map(([name, inside]) => {
    const node = el("details", { className: "folder" }, el("summary", {}, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE8B7" }), el("span", { dir: "auto", textContent: name }), el("small", { textContent: String(inside.length) })));
    // The rows are made only when they are seen: there may be thousands.
    const fill = () => { if (node.open && node.childElementCount < 2) node.append(make(inside)); };
    node.open = all && inside.length < 60 || openFolders.has(name) || openFolders.has(name.split(" / ")[0]);
    node.ontoggle = () => { fill(); if (!all) openFolders[node.open ? "add" : "delete"](name); };
    fill();
    return node;
  })];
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
const PANEL_NAMES = { history: tr("History"), bookmarks: tr("Bookmarks"), media: tr("Music and video"), customize: tr("Customize Dust") };
$("panel-close").onclick = () => send("panel", { name: null });
$("panel").onkeydown = e => { if (e.key === "Escape") send("panel", { name: null }); };
function showPanel() {
  const name = state.fullscreen ? null : state.panel;
  $("panel").hidden = !name;
  if (name !== shownPanel) {
    shownPanel = name;
    syncPanel = () => {};
    $("panel-tools").replaceChildren();
    $("panel-body").replaceChildren(...(name ? panels[name]() : []));
    $("panel-body").scrollTop = 0;
    $("panel-title").textContent = PANEL_NAMES[name] ?? "";
    $("panel").dataset.panel = name ?? "";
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
  list.replaceChildren(...(kind === "history" ? byDay(items, make) : inFolders(items, part => el("div", {}, ...part.map(make)), !!listQuery)));
  if (!items.length) list.append(nothing(listQuery ? "\uE721" : kind === "history" ? "\uE81C" : "\uE734", listQuery ? tr("Nothing matches.") : kind === "history" ? tr("Pages you visit appear here.") : tr("Click the star in the address bar to keep a page here.")));
}

const panels = {
  history() {
    let last = state.address;
    syncPanel = () => { if (!state.loading && state.address !== last) { last = state.address; setTimeout(() => shownPanel === "history" && askList("history"), 300); } };
    if (state.private) return [nothing("\uE727", tr("Private windows keep no history."))];
    return listPanel("history", tr("Search history"), button(tr("Clear history"), () => send("clear_history"), "soft wide"));
  },
  bookmarks: () => state.private ? [nothing("\uE727", tr("Private windows save nothing, so there are no bookmarks here."))] : listPanel("favorites", tr("Search bookmarks")),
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

let lookTimer = 0, lookWaits = null;
/** Changes the look. While a color is being dragged, only the newest one is sent. */
function setLook(change) {
  // A state that came in the meantime doesn't know yet what still waits to be sent.
  const look = structuredClone(lookWaits ?? state.look);
  change(look);
  state.look = lookWaits = look;
  clearTimeout(lookTimer);
  lookTimer = setTimeout(sendLook, 30);
}
/** What was changed goes out now, before something that builds on it. */
function sendLook() {
  if (!lookWaits) return;
  clearTimeout(lookTimer);
  send("set_look", { look: lookWaits });
  lookWaits = null;
}
const PLAIN = { color: null, glow: null, shine: null, light: {}, dark: {}, corners: 12, font: "dust", frame: "float", tabs: "pill" };
/** Whole looks: a colour, the one it turns into, a background, round corners and letters. What fits together was chosen by eye. */
const THEMES = [
  // Only the light in the corner.
  ["Dust", null, null, "plain", 12, "dust"], [tr("Sunset"), "#e0703a", "#cf4f86", "plain", 16, "dust"], [tr("Lavender"), "#8f82d8", "#d884b8", "plain", 20, "rounded"],
  [tr("Mint"), "#1f9a84", "#4aa7d8", "plain", 16, "dust"], [tr("Cherry"), "#d23f57", "#8f3fc0", "plain", 14, "dust"], [tr("Paper"), "#a08a5c", "#b5a27c", "plain", 4, "book"],
  // With a picture.
  [tr("Northern lights"), "#12897a", "#7a5be0", "aurora", 16, "dust"], [tr("Ocean"), "#2f78d8", "#1fa3b4", "silk", 14, "dust"], [tr("Dunes"), "#c96f4a", "#d9a441", "dunes", 12, "dust"],
  [tr("Rose"), "#cf4f86", "#e08a5a", "velvet", 18, "rounded"], [tr("Forest"), "#3f8060", "#7f9a3c", "mist", 12, "dust"], [tr("Ember"), "#c7403c", "#e0862f", "ember", 10, "dust"],
].map(([name, color, glow, scene, corners, font]) => ({ name, scene, style: { color, glow, shine: null, corners, font } }));
const wears = ({ scene, style }) => (state.look.scene || (state.look.picture ? "" : "plain")) === scene && Object.entries(style).every(([k, v]) => state.look.style[k] === v) && !Object.keys(state.look.style[state.dark ? "dark" : "light"]).length;
/** A small window in the colours of a theme. `sync` paints it for the light or the dark look. */
function miniWindow(one, two, scene, picture, light = one) {
  const page = el("i"), node = el("span", { className: "mini", ariaHidden: "true" }, el("i"), el("i"), page, el("b"));
  if (picture) page.append(el("img", { src: picture, alt: "" }));
  page.classList.toggle("lit", scene === "plain");
  node.sync = () => {
    const ground = state.dark ? "#14161d 74%" : "#ffffff 72%";
    for (const [part, value] of [["--one", `color-mix(in srgb, ${one}, ${ground})`], ["--two", `color-mix(in srgb, ${two}, ${ground})`], ["--sheet", state.dark ? "#12141a" : "#fff"], ["--dot", one], ["--light", light]]) node.style.setProperty(part, value);
  };
  return node;
}
const AT_ONCE = 3;
/** The gallery, for the panel and for the settings. The calm ones stand first. `follow` is told how to bring it up to date. */
function themeGallery(follow) {
  const pictures = samplesOf(), names = Object.keys(SCENES);
  const rows = [[tr("Corner light"), THEMES.filter(t => t.scene === "plain")], [tr("With a picture"), THEMES.filter(t => t.scene !== "plain")]].map(([title, themes]) => {
    const tiles = themes.map(theme => {
      const { style: { color, glow }, scene, name } = theme, b = button("", () => setLook(l => { Object.assign(l.style, structuredClone(theme.style), { light: {}, dark: {} }); l.scene = scene; }), "theme");
      const mini = miniWindow(color ?? "#4659c9", glow ?? "#a46bd0", scene, pictures[names.indexOf(scene)]);
      follow(() => { mini.sync(); b.ariaPressed = String(wears(theme)); });
      b.dataset.look = name;
      b.append(mini, el("span", { textContent: name }));
      return b;
    });
    let open = false;
    const more = button("", () => { open = !open; show(); }, "more-themes");
    // The one in use is never hidden.
    const show = () => { const all = open || tiles.slice(AT_ONCE).some(b => b.ariaPressed === "true"); tiles.slice(AT_ONCE).forEach(b => { b.hidden = !all; }); more.textContent = open ? tr("Show less") : tr("Show more"); more.ariaExpanded = String(all); more.hidden = all && !open; };
    follow(show);
    return el("div", { className: "theme-row" }, el("div", { className: "theme-row-head" }, el("h4", { textContent: title }), more), el("div", { className: "themes", role: "group", ariaLabel: title }, ...tiles));
  });
  return el("div", { className: "theme-rows" }, ...rows);
}
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const PART_NAMES = { strip: tr("Row of tabs"), bar: tr("Toolbar and panels"), field: tr("Address box and fields"), page: tr("Dust's own pages"), text: tr("Text"), accent: tr("Buttons and highlights"), line: tr("Thin lines"), mote: tr("Dust in the air") };
const BUTTON_NAMES = { extensions: tr("Extensions"), private: tr("Private window"), history: tr("History"), bookmarks: tr("Bookmarks"), copy_link: tr("Copy link"), devtools: tr("Developer tools"), media: tr("Music and video"), downloads: tr("Downloads"), find: tr("Find in page"), print: tr("Print"), focus: tr("Focus mode"), customize: tr("Customize"), profile: tr("Profile"), assistant: tr("Assistant"), tasks: tr("Task manager"), time: tr("Screen time") };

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

  const glow = follow(el("input", { type: "color", ariaLabel: tr("The color it turns into"), oninput: e => setLook(l => { l.style.glow = e.target.value; }) }), n => { n.value = state.look.style.glow ?? state.colors["strip-end"]; });

  // Only the light in the corner of the homepage.
  const shine = follow(el("input", { type: "color", ariaLabel: tr("Glow color"), oninput: e => setLook(l => { l.style.shine = e.target.value; }) }), n => { n.value = state.look.style.shine ?? state.colors.accent; });
  shine.id = "shine";
  const glows = el("div", { className: "swatches glows", role: "group", ariaLabel: tr("Glow color") }, ...[["Blue", "#4f6bed"], ["Purple", "#8250c4"], ["Pink", "#cf4f86"], ["Red", "#d23f57"], ["Orange", "#e0703a"], ["Gold", "#c99a1a"], ["Green", "#3c9a56"], ["Teal", "#1f9a94"]].map(([name, color]) => {
    const b = swatch(tr(name), color, color, () => setLook(l => { l.style.shine = color; }));
    syncs.push(() => { b.ariaPressed = String(state.look.style.shine === color); });
    return b;
  }));
  const noShine = icon("\uE7A7", tr("{0~}: back to normal", tr("Glow color")), () => setLook(l => { l.style.shine = null; }));
  const shining = setting(tr("Glow color"), noShine, shine);
  syncs.push(() => { noShine.disabled = !state.look.style.shine; glowGroup.hidden = chosen() !== "plain"; });

  const which = heading("");
  syncs.push(() => { which.textContent = state.dark ? tr("Every part, dark look") : tr("Every part, light look"); });
  const parts = Object.entries(PART_NAMES).map(([part, label]) => {
    const input = follow(el("input", { type: "color", ariaLabel: label, oninput: e => setLook(l => { l.style[mode()][part] = e.target.value; }) }), n => { n.value = state.look.style[mode()][part] ?? state.colors[part === "text" ? "page-text" : part]; });
    input.dataset.part = part;
    const undo = icon("\uE7A7", tr("{0~}: back to normal", label), () => setLook(l => { delete l.style[mode()][part]; }));
    syncs.push(() => { undo.disabled = !(part in state.look.style[mode()]); });
    return setting(label, undo, input);
  });


  const list = el("div");
  let shownList = "";
  syncs.push(() => {
    // The place of one that is off is kept, but it can't be chosen until it is on.
    const off = state.extensions.filter(x => !x.on).map(x => `ext:${x.id}`), on = state.look.buttons.filter(b => !off.includes(b)), key = on.join();
    if (key === shownList) return;
    shownList = key;
    const focused = document.activeElement?.dataset?.key;
    const move = (name, by) => setLook(l => { const to = l.buttons.indexOf(on[on.indexOf(name) + by]); l.buttons.splice(to, 0, ...l.buttons.splice(l.buttons.indexOf(name), 1)); });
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
  const save = button(tr("Save"), () => { sendLook(); send("save_theme", { name: name.value.trim() || tr("My theme {0}", state.look.saved.length + 1) }); name.value = ""; }, "primary");
  save.id = "save-theme";
  const saved = el("div", { className: "themes mine" });
  let shownSaved = "";
  syncs.push(() => {
    const key = JSON.stringify([state.look, state.dark, !!ownPicture]);
    if (key === shownSaved) return;
    shownSaved = key;
    const pictures = samplesOf(), names = Object.keys(SCENES);
    // Whether it is just as it was kept, with what is behind the homepage.
    const worn = ({ style, back }) => same(style, state.look.style) && (!back || back.picture ? !back || state.look.picture && !state.look.scene && back.picture === state.look.picture_key : back.scene === chosen());
    saved.replaceChildren(...state.look.saved.map(s => {
      const use = button("", () => { sendLook(); send("wear_theme", { name: s.name }); }, "theme"), one = s.style[mode()].strip ?? s.style.color ?? "#4659c9", scene = s.back?.scene || "plain";
      use.dataset.theme = s.name;
      use.ariaPressed = String(worn(s));
      const mini = miniWindow(one, s.style.glow ?? "#a46bd0", s.back?.picture ? "" : scene, s.back?.picture ? s.back.picture === state.look.picture_key ? ownPicture : null : pictures[names.indexOf(scene)], s.style.shine ?? one);
      mini.sync();
      if (s.back?.picture && s.back.picture !== state.look.picture_key) mini.children[2].append(el("span", { className: "icon", textContent: "\uE8B9" }));
      use.append(mini, el("span", { dir: "auto", textContent: s.name }));
      return el("div", { className: "own-theme" }, use, icon("\uE711", tr("Delete {0}", s.name), () => setLook(l => { l.saved = l.saved.filter(x => x.name !== s.name); }), "quiet"));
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
    scenes.append(sceneTile("plain", tr("Corner light"), null, () => setLook(l => { l.scene = "plain"; })), ...Object.entries(SCENES).map(([name, [label]], i) => sceneTile(name, label, pictures[i], () => setLook(l => { l.scene = name; }))), own);
  };
  syncs.push(() => {
    own.hidden = !state.look.picture;
    if (state.look.picture && !state.private && filled) { if (ownPicture) own.querySelector("img").src = ownPicture; else send("background"); }
    for (const b of scenes.children) b.ariaPressed = String(b.dataset.scene === chosen());
  });
  const motes = lookFlip(tr("Dust in the air"), "motes"), moving = lookFlip(tr("Moving background"), "moving");
  syncs.push(() => { dim.hidden = chosen() === "plain"; motes.hidden = chosen() !== "plain"; moving.hidden = chosen() === "plain" && !state.look.motes; });

  const every = el("details", { className: "every" }, el("summary", { textContent: tr("Color every part yourself") }), which, ...parts, el("p", { textContent: tr("Text that would be hard to read gets a clearer color.") }));
  /** What belongs together, under a name of its own. */
  const group = (title, ...nodes) => el("section", { className: "part-group", ariaLabel: title }, el("h3", { textContent: title }), ...nodes);
  const glowGroup = group(tr("Glow color"), glows, shining);
  const layout = segments(tr("Tab layout"), [["top", tr("Horizontal")], ["left", tr("Left")], ["right", tr("Right")]], () => tabLayout(), setTabLayout);
  const narrow = lookFlip(tr("Only icons, until you point at them"), "tabs_narrow");
  syncs.push(() => { narrow.hidden = !state.look.side_tabs; });
  const tabs = {
    themes: [tr("Themes"), "\uE771", [group(tr("Light or dark"), segments(tr("Light or dark"), [["Light", tr("Light")], ["Dark", tr("Dark")], ["System", tr("Windows")]], () => state.settings.theme, theme => send("set_theme", { theme }))),
      group(tr("Themes"), themeGallery(f => syncs.push(f))),
      group(tr("My themes"), el("p", { textContent: tr("A theme of your own keeps the colors, the letters and the background you have now.") }), saved, el("div", { className: "keep" }, name, save)),
      button(tr("Back to Dust's own look"), () => setLook(l => { l.style = structuredClone(PLAIN); }), "soft wide")]],
    background: [tr("Background"), "\uE8B9", [group(tr("Background"), scenes, button(tr("Choose your own picture"), () => file.click(), "soft wide"), file, problem, noPicture), glowGroup, group(tr("Details"), moving, dim, motes)]],
    colors: [tr("Colors"), "\uE790", [group(tr("Color"), el("div", { className: "swatches" }, ...swatches), setting(tr("Any color you like"), anyColor), setting(tr("Turns into"), glow)), group(tr("Every part"), every)]],
    fonts: [tr("Fonts"), "\uE8D2", [group(tr("Font of Dust"), fontCards(tr("Font of Dust"), Object.entries(FONTS).map(([value, [title, face]]) => [value, title, face]), () => state.look.style.font, v => setLook(l => { l.style.font = v; }), follow), setting(tr("Another one"), follow(dustFonts(tr("Font of Dust")), n => n.mark()))),
      group(tr("Font of websites"), el("p", { textContent: tr("Every website in one font. Signs and code keep their own. Counts from the next page on.") }), fontCards(tr("Font of websites"), SITE_FONTS.map(n => [n, n || tr("As each site wants"), n ? `"${n}"` : "var(--font)"]), () => state.settings.site_font, v => choose("site_font", v), follow), setting(tr("Another one"), follow(siteFonts(tr("Font of websites")), n => n.mark())))]],
    toolbar: [tr("Tabs and toolbar"), "\uE737", [group(tr("Tab layout"), layout, narrow), group(tr("Shape of the tabs"), segments(tr("Shape of the tabs"), TAB_SHAPES, () => state.look.style.tabs, v => setLook(l => { l.style.tabs = v; }))),
      group(tr("Shape of the window"), segments(tr("Shape of the window"), FRAMES, () => state.look.style.frame, v => setLook(l => { l.style.frame = v; })), range(tr("Round corners"), 20, () => state.look.style.corners, v => setLook(l => { l.style.corners = v; })), setting(tr("Space"), segments(tr("Space"), [["compact", tr("Compact")], ["normal", tr("Normal")], ["roomy", tr("Roomy")]], () => state.look.density, d => setLook(l => { l.density = d; })))),
      group(tr("Toolbar"), lookFlip(tr("Bookmarks bar"), "bookmarks_bar"), lookFlip(tr("Open profiles beside the tabs"), "people_row"), lookFlip(tr("Address on the left"), "address_left"), lookFlip(tr("Full address"), "full_address")), group(tr("Buttons"), list)]],
    home: [tr("Homepage"), "\uE80F", [group(tr("Personal shortcuts"),
      lookFlip(tr("Show personal shortcuts"), "home_shortcuts"),
      segments(tr("Shortcut appearance"), [["tiles", tr("Tiles")], ["menu", tr("Links menu")]], () => state.look.shortcuts_layout || "tiles", value => setLook(l => { l.shortcuts_layout = value; })),
      setting(tr("Shortcut position"), follow(pickOne(tr("Shortcut position"), [["under_search",tr("Below search")],["top_left",tr("Top left")],["top_right",tr("Top right")],["bottom_left",tr("Bottom left")],["bottom_right",tr("Bottom right")]], value => setLook(l => { l.shortcuts_position = value; })), n => { n.value = state.look.shortcuts_position || "under_search"; })),
      el("p", { textContent: tr("Add your own names and links from the homepage. Hiding shortcuts keeps them saved.") })), group(tr("What it shows"), lookFlip(tr("Clock and date"), "clock"), lookFlip(tr("Screen time of today"), "screen_time"),
      flip(tr("Greeting"), () => state.look.style.home_greeting !== false, on => setLook(l => { l.style.home_greeting = on; })),
      lookFlip(tr("Bookmarks"), "home_bookmarks"), flip(tr("Frequently visited sites"), () => state.settings.frequent, on => send("set_frequent", { on }))),
      group(tr("Details"), flip(tr("Text shadow"), () => state.look.style.text_shadow !== false, on => setLook(l => { l.style.text_shadow = on; })),
      flip(tr("Search shadow"), () => state.look.style.search_shadow !== false, on => setLook(l => { l.style.search_shadow = on; })),
      flip(tr("Search border"), () => state.look.style.search_border !== false, on => setLook(l => { l.style.search_border = on; })))]],
  };
  const sheets = Object.entries(tabs).map(([id, [title, , nodes]]) => { const node = el("div", { className: "sheet-part", role: "tabpanel", ariaLabel: title }, ...nodes); node.dataset.sheet = id; return node; });
  const bar = el("div", { className: "part-tabs", role: "tablist" }, ...Object.entries(tabs).map(([id, [title, glyph]]) => { const b = button("", () => { seek.value = ""; look(); turnTo(id); }); b.append(el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("span", { className: "label", textContent: title })); b.role = "tab"; b.dataset.tab = id; return b; }));
  bar.onkeydown = e => {
    const by = { ArrowRight: WAY, ArrowLeft: -WAY, ArrowDown: 2, ArrowUp: -2 }[e.key];
    if (!by) return;
    e.preventDefault();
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
  // Typing shows what fits from every part at once.
  const seek = el("input", { id: "custom-seek", className: "box", type: "search", placeholder: tr("Find something to change"), ariaLabel: tr("Find something to change"), autocomplete: "off", spellcheck: false, oninput: () => look() });
  const none = el("p", { className: "none-found", textContent: tr("Nothing fits. Try another word."), hidden: true });
  const wordsOf = node => [node.textContent, ...[...node.querySelectorAll("[aria-label]")].map(n => n.ariaLabel)].join(" ").toLocaleLowerCase(LOCALE);
  function look() {
    const text = seek.value.trim().toLocaleLowerCase(LOCALE);
    let found = 0;
    if (text) fill();
    for (const sheet of sheets) {
      const whole = sheet.ariaLabel.toLocaleLowerCase(LOCALE).includes(text);
      for (const g of sheet.children) { const fits = !text || g.classList.contains("part-group") && (whole || wordsOf(g).includes(text)); g.classList.toggle("not-found", !fits); if (text && fits) found++; }
      sheet.hidden = text ? ![...sheet.children].some(g => !g.classList.contains("not-found")) : sheet.dataset.sheet !== customTab;
    }
    bar.classList.toggle("not-found", !!text);
    none.hidden = !text || found > 0;
  }
  syncPanel = () => syncs.forEach(sync => sync());
  turnTo(customTab);
  return [...(state.private ? [el("p", { textContent: tr("Private windows keep their own colors. Your choices show in normal windows.") })] : []), seek, bar, none, ...sheets];
}
let customTab = "themes";
/** Where the tabs stand: in a row at the top, or one below the other at a side. */
const tabLayout = () => !state.look.side_tabs ? "top" : state.look.tabs_right ? "right" : "left";
const setTabLayout = place => setLook(l => { l.side_tabs = place !== "top"; if (place !== "top") l.tabs_right = place === "right"; });
const FRAMES = [["float", tr("Floating page")], ["full", tr("Edge to edge")]], TAB_SHAPES = [["pill", tr("Floating")], ["joined", tr("Joined")], ["line", tr("Line")]];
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
  sheet.querySelector(".head").append(button(tr("Open folder"), () => send("downloads_folder")), button(tr("Clear list"), () => send("downloads_clear")));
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
    const update=button(tr("Update"),say("extension_update"));
    if(state.updating===x.id){update.disabled=true;update.ariaBusy="true";update.ariaLabel=tr("Checking…");const placeholder=el("span",{className:"skeleton",ariaHidden:"true"});placeholder.style.width="60px";update.replaceChildren(placeholder)}
    const actions = el("div", { className: "actions" }, ...[x.on && x.popup && button(tr("Open"), say("extension_open", { page: "popup" })), x.on && x.options && button(tr("Options"), say("extension_open", { page: "options" })), x.store && update, button(tr("Remove"), say("extension_remove"))].filter(Boolean));
    return el("section", { className: "card item" }, el("div", {}, el("h2", { textContent: x.name }), el("p", { textContent: [tr("Version {0}", x.version), x.about].filter(Boolean).join(". ") })),
      toggle(tr("{0} is on", x.name), x.on, e => send("extension_on", { id: x.id, on: e.target.checked })), ...(x.pending ? [el("p", {textContent: tr("Imported. Turn on to review permissions before it runs.")})] : []), ...(x.powers.length ? [el("ul", {}, ...x.powers.map(p => el("li", { textContent: p })))] : []), ...(x.reaches && !x.pending ? [sitesOf(x)] : []), actions);
  });
  cards.forEach((card, i) => {
    const name = `ext:${state.extensions[i].id}`, shown = state.look.buttons.includes(name);
    // One that is off can't be pinned.
    if (state.extensions[i].on) card.querySelector(".actions").prepend(button(shown ? tr("Hide from the toolbar") : tr("Show in the toolbar"), () => { send("pin_button", { name, on: !shown }); shownView = ""; }));
  });
  const none = el("div", { className: "empty" }, el("span", { className: "icon", textContent: "\uEA86" }), el("b", { textContent: tr("No extensions yet") }), el("p", { textContent: tr("Extensions add things to Dust, such as blocking ads or checking your spelling.") }));
  return page(tr("Extensions"), el("p", { textContent: tr("Open Chrome's store, choose an extension and press Add to Dust. Dust checks the maker's signature and tells you what the extension can do before it is added. Some need Chrome itself and won't fully work. They never run in private windows.") }),
    el("div", { className: "actions" }, ...add), el("div", { className: "sheet-gap" }), ...(cards.length ? cards : [none]));
};

// Profiles

const dots = (now, choose) => colorDots(COLORS, now, choose);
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
      if (!mine) open.onpointerenter = () => warm(p.id);
      open.append(person(p), el("b", { textContent: p.name }), el("small", { textContent: [mine && tr("You are here"), starts && tr("Opens with Dust")].filter(Boolean).join(" \u00b7 ") || tr("Open") }));
      open.title = mine ? "" : p.name;
      const pencil = icon("\uE70F", tr("Edit {0}", p.name), () => editPerson(p.id));
      pencil.classList.add("pencil");
      const tools = el("div", { className: "tools" }, pencil);
      if (p.id !== "first") { const bin = icon("\uE74D", tr("Delete {0}", p.name), () => send("profile_delete", { id: p.id })); bin.classList.add("bin"); tools.append(bin); }
      if (!mine && state.row.includes(p.id)) tools.prepend(icon("\uE711", tr("Close {0}", p.name), () => send("profile_close", { id: p.id })));
      const node = el("section", { className: `card who${mine ? " mine" : ""}` }, open, tools);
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
      el("div", { className: "more" }, button(tr("Put on the desktop"), () => profileShortcut(p.id)), ...(mine ? [button(tr("Its colors and look"), () => openPanel("customize")), button(tr("Its keyboard shortcuts"), () => send("shortcut", { name: "help" }))] : []),
        ...(p.id === "first" ? [] : [button(tr("Delete"), () => send("profile_delete", { id: p.id }), "danger")])),
      ...(p.id === "first" ? [el("small", { textContent: tr("This is the first profile. It can be renamed, but not deleted.") })] : []),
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
