"use strict";
// Titles and addresses come from websites: they are only ever inserted as text.
const $ = id => document.getElementById(id);
const send = (cmd, data = {}) => chrome.webview.postMessage({ cmd, ...data });
const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};
const button = (text, onclick, className = "") => el("button", { type: "button", textContent: text, onclick, className });

let state = null;
let shownView = "";

// Toolbar

for (const [id, cmd] of Object.entries({
  back: "back", forward: "forward", downloads: "show_downloads", "new-tab": "new_tab",
  minimize: "minimize", maximize: "maximize", close: "close",
})) $(id).onclick = () => send(cmd);

$("reload").onclick = () => send(state.loading ? "stop" : "reload");
const below = node => {
  const r = node.getBoundingClientRect();
  return { x: Math.round(r.left * devicePixelRatio), y: Math.round(r.bottom * devicePixelRatio) };
};
$("menu").onclick = e => send("menu", below(e.currentTarget));
$("home").onclick = () => send("shortcut", { name: "home" });
$("star").onclick = () => send("shortcut", { name: "favorite" });
$("address-form").onsubmit = e => {
  e.preventDefault();
  const text = $("address").value.trim();
  if (text) { $("address").blur(); send("go", { text }); }
};
$("address").onfocus = () => { $("address").value = state.address; $("address").select(); };
$("address").onblur = () => showAddress();
$("address").onkeydown = e => {
  if (e.key === "Escape") { $("address").blur(); send("focus_page"); }
  submitKeys(e, $("address"));
};
// Ctrl+Enter turns "dust" into www.dust.com, and Alt+Enter opens in a new tab.
function submitKeys(e, box) {
  const text = box.value.trim();
  if (e.key !== "Enter" || !text || !(e.ctrlKey || e.altKey)) return;
  e.preventDefault();
  const name = e.ctrlKey && /^[\p{L}\p{N}-]+$/u.test(text) ? `www.${text}.com` : text;
  box.blur();
  send("go", { text: name, new_tab: e.altKey });
}

function showAddress() {
  if (!(document.hasFocus() && document.activeElement === $("address"))) $("address").value = state.host;
  const security = $("security");
  const [icon, label] = {
    secure: ["\uE72E", "Secure connection"], insecure: ["Not secure", "Not secure"],
    local: ["\uE7F8", "On this computer"], none: ["\uE721", "Search"],
  }[state.security];
  security.textContent = icon;
  security.ariaLabel = security.title = label;
  security.className = state.security === "insecure" ? "insecure" : "icon";
}

// Tabs

let dragging = null;
let shownActive = null;
const tabNodes = new Map(); // kept between updates, so a click is never lost to a redraw
const tabIcons = new Map();

function makeTab(id) {
  const icon = el("span", { className: "site" });
  const name = el("span", { className: "name" });
  const sound = button("", e => { e.stopPropagation(); send("tab_action", { id, action: "mute" }); }, "icon sound");
  const close = button("\uE8BB", e => { e.stopPropagation(); send("close_tab", { id }); }, "icon close");
  const node = el("div", { tabIndex: 0 }, icon, name, sound, close);
  node.role = "tab";
  node.onpointerdown = e => {
    if (e.button !== 0 || e.target === close || e.target === sound) return;
    dragging = id;
    if (id !== state.active) send("select_tab", { id });
  };
  node.onauxclick = e => { if (e.button === 1) send("close_tab", { id }); };
  node.onmousedown = e => { if (e.button === 1) e.preventDefault(); };
  node.oncontextmenu = e => send("tab_menu", { id, x: Math.round(e.clientX * devicePixelRatio), y: Math.round(e.clientY * devicePixelRatio) });
  node.onkeydown = e => { if (e.key === "Enter" && e.target === node) send("select_tab", { id }); };
  return { node, icon, name, sound, close, shownIcon: null };
}
function showTabs() {
  const bar = $("tabs");
  for (const id of tabNodes.keys()) if (!state.tabs.some(t => t.id === id)) { tabNodes.get(id).node.remove(); tabNodes.delete(id); tabIcons.delete(id); }
  state.tabs.forEach((tab, at) => {
    if (!tabNodes.has(tab.id)) tabNodes.set(tab.id, makeTab(tab.id));
    const t = tabNodes.get(tab.id);
    if (bar.children[at] !== t.node) bar.insertBefore(t.node, bar.children[at] ?? null);
    t.node.className = `tab${tab.loading ? " loading" : ""}${tab.pinned ? " pinned" : ""}`;
    t.node.title = t.node.ariaLabel = tab.title;
    t.node.ariaSelected = String(tab.id === state.active);
    t.name.textContent = tab.title;
    t.close.ariaLabel = `Close ${tab.title}`;
    t.sound.hidden = !tab.playing && !tab.muted;
    t.sound.textContent = tab.muted ? "\uE74F" : "\uE767";
    t.sound.ariaLabel = t.sound.title = tab.muted ? "Unmute" : "Mute";
    const icon = (tab.web && tabIcons.get(tab.id)) || (tab.web ? "\uE774" : "\uE80F");
    if (icon !== t.shownIcon) {
      t.shownIcon = icon;
      t.icon.classList.toggle("icon", !icon.startsWith("data:"));
      t.icon.replaceChildren(icon.startsWith("data:") ? el("img", { src: icon, alt: "" }) : icon);
    }
  });
  if (shownActive !== state.active) { shownActive = state.active; tabNodes.get(state.active)?.node.scrollIntoView({ inline: "nearest", block: "nearest" }); }
}
$("tabs").onwheel = e => { $("tabs").scrollLeft += e.deltaY || e.deltaX; };
addEventListener("pointermove", e => {
  if (dragging === null || !(e.buttons & 1)) { dragging = null; return; }
  const from = state.tabs.findIndex(t => t.id === dragging);
  const to = state.tabs.findIndex(t => {
    const r = tabNodes.get(t.id).node.getBoundingClientRect();
    return e.clientX >= r.left && e.clientX < r.right;
  });
  if (from < 0 || to < 0 || from === to || state.tabs[from].pinned !== state.tabs[to].pinned) return;
  // Swap only past the middle, so tabs of different widths don't jump back and forth.
  const r = tabNodes.get(state.tabs[to].id).node.getBoundingClientRect();
  const middle = r.left + r.width / 2;
  if (to > from ? e.clientX > middle : e.clientX < middle) send("move_tab", { id: dragging, to });
});
addEventListener("pointerup", () => { dragging = null; });

// Questions and find

// A click aimed at the page must not land on a question that has only just appeared.
const SETTLE_MS = 500;
let promptId = null, promptSince = 0, viewSince = 0;
const answer = allow => { if (state.prompt && performance.now() - promptSince > SETTLE_MS) send("answer", { id: state.prompt.id, allow }); };
$("allow").onclick = () => answer(true);
$("deny").onclick = () => answer(false);
$("find").onsubmit = e => { e.preventDefault(); send("find_next"); };
$("find-text").oninput = e => send("find", { text: e.target.value });
$("find-text").onkeydown = e => {
  if (e.key === "Escape") send("find_close");
  if (e.key === "Enter" && e.shiftKey) { e.preventDefault(); send("find_previous"); }
};
$("find-previous").onclick = () => send("find_previous");
$("find-done").onclick = () => send("find_close");

function showBars() {
  const id = state.prompt?.id ?? null;
  if (id !== promptId) { promptId = id; promptSince = performance.now(); }
  $("prompt").hidden = !state.prompt;
  if (state.prompt) {
    $("prompt-text").textContent = state.prompt.text;
    $("allow").textContent = state.prompt.allow;
    $("deny").textContent = state.prompt.deny;
  }
  $("find").hidden = !state.find;
  if (state.find) $("find-count").textContent = !state.find.text ? "" : state.find.count ? `${state.find.index} of ${state.find.count}` : "No matches";
  else $("find-text").value = "";
  $("notice").hidden = !state.notice;
  $("notice").textContent = state.notice;
}

// Our own pages

const page = (title, ...children) => {
  const done = button("Done", () => send("close_view"));
  return el("section", { className: "sheet" }, el("div", { className: "head" }, el("h1", { textContent: title }), done), ...children);
};
const choice = (type, name, label, checked, onchange) =>
  el("label", { className: "choice" }, el("input", { type, name, checked, onchange }), label);

const views = {
  start() {
    const label = `Search ${state.settings.engine ?? "the web"} or enter website name`;
    const input = el("input", { id: "home-search", placeholder: label, ariaLabel: label, autocomplete: "off", spellcheck: false });
    input.onkeydown = e => submitKeys(e, input);
    const form = el("form", {}, input);
    form.onsubmit = e => { e.preventDefault(); if (input.value.trim()) send("go", { text: input.value }); };
    const home = el("section", { className: "home" }, el("div", { className: "clock" }), el("div", { className: "date" }));
    if (state.private) home.append(el("p", { className: "private-note", textContent: "This is a private window. It doesn't keep history or cookies once all private windows are closed. Websites, your network and your internet provider can still see your visits, and downloaded files stay on this computer." }));
    home.append(form, el("div", { id: "sites" }));
    send("home");
    return [el("div", { className: "air", ariaHidden: "true" }, el("canvas", { id: "motes" })), home];
  },
  insecure() {
    const actions = el("div", { className: "actions" }, button("Go back", () => send("insecure_back"), "primary"),
      button("Continue anyway", () => { if (performance.now() - viewSince > SETTLE_MS) send("insecure_continue", { url: state.address }); }));
    return el("section", { className: "sheet start" }, el("h1", { textContent: "This connection isn't secure" }),
      el("p", { textContent: `${state.host} couldn't be opened over a secure connection. Other people on your network could read or change what you see and type there.` }), actions);
  },
  shortcuts: () => page("Keyboard shortcuts", ...shortcutList.flatMap(([title, ...rows]) => [
    el("h2", { textContent: title }),
    el("dl", { className: "keys" }, ...rows.flatMap(([what, ...ways]) => [
      el("dt", { textContent: what }),
      el("dd", {}, ...ways.flatMap((way, i) => [...(i ? [" or "] : []), ...way.split(" ").flatMap((key, k) => [...(k ? [" + "] : []), el("kbd", { textContent: key })])]))]))])),
  crashed: () => el("section", { className: "sheet start" }, el("h1", { textContent: "This page stopped working" }),
    el("p", { textContent: "Reloading usually fixes it. Anything typed into the page may be lost." }),
    el("div", { className: "actions" }, button("Reload", () => send("reload"), "primary"))),
  history: () => library("History", "history"),
  favorites: () => library("Favorites", "favorites"),
  downloads() {
    const rows = state.downloads.map(d => {
      const text = el("div", { className: "open" }, el("span", { textContent: d.name, title: d.name }), el("small", { textContent: d.status }));
      if (d.active) text.append(el("progress", d.total > 0 ? { max: d.total, value: d.received } : {}));
      const row = el("div", { className: "row" }, text);
      if (d.review) row.append(button("Review", () => send("download_review", { id: d.id })));
      if (d.active) row.append(button("Cancel", () => send("download_cancel", { id: d.id })));
      if (d.done) row.append(button("Open", () => send("download_open", { id: d.id })), button("Show in folder", () => send("download_show", { id: d.id })));
      return row;
    });
    return page("Downloads", ...(rows.length ? rows : [el("p", { textContent: "Files you download appear here until you close the browser." })]));
  },
  settings() {
    const s = state.settings;
    return page("Settings",
      el("h2", { textContent: "Search engine" }),
      ...s.engines.map(name => choice("radio", "engine", name, name === s.engine, () => send("set_search", { name }))),
      el("h2", { textContent: "Appearance" }),
      ...[["System", "Match Windows"], ["Light", "Light"], ["Dark", "Dark"]].map(([theme, label]) =>
        choice("radio", "theme", label, theme === s.theme, () => send("set_theme", { theme }))),
      el("h2", { textContent: "When the browser opens" }),
      choice("checkbox", "restore", "Reopen the tabs from last time", s.restore, e => send("set_restore", { on: e.target.checked })),
      el("h2", { textContent: "Homepage" }),
      choice("checkbox", "frequent", "Show frequently visited sites", s.frequent, e => send("set_frequent", { on: e.target.checked })),
      el("h2", { textContent: "Privacy" }),
      el("p", { textContent: "Clearing removes your history, cookies and saved website files. You will be signed out of websites. Favorites stay." }),
      button("Clear browsing data", () => send("clear_data"), "primary"),
      el("h2", { textContent: "About" }),
      el("p", { textContent: `Dust ${s.version}, using Microsoft Edge WebView2 ${s.engine_version}.` }));
  },
};

const shortcutList = [
  ["Editing", ["Copy", "Ctrl C"], ["Paste", "Ctrl V"], ["Paste as plain text", "Ctrl Shift V"], ["Cut", "Ctrl X"], ["Undo", "Ctrl Z"], ["Redo", "Ctrl Y", "Ctrl Shift Z"], ["Select all", "Ctrl A"]],
  ["Tabs and windows", ["New tab", "Ctrl T"], ["Close tab", "Ctrl W", "Ctrl F4"], ["Reopen closed tab", "Ctrl Shift T"], ["Next tab", "Ctrl Tab", "Ctrl PageDown"], ["Previous tab", "Ctrl Shift Tab", "Ctrl PageUp"],
    ["Go to tab 1 to 8", "Ctrl 1"], ["Go to the last tab", "Ctrl 9"], ["Move tab", "Ctrl Shift PageUp", "Ctrl Shift PageDown"], ["New window", "Ctrl N"], ["New private window", "Ctrl Shift N"], ["Close window", "Ctrl Shift W", "Alt F4"], ["Full screen", "F11"]],
  ["Address bar", ["Go to the address bar", "Ctrl L", "Alt D", "F6"], ["Search from the toolbar or homepage", "Ctrl K", "Ctrl E"], ["Add www. and .com", "Ctrl Enter"], ["Open in a new tab", "Alt Enter"]],
  ["Pages", ["Back", "Alt ←"], ["Forward", "Alt →"], ["Homepage", "Alt Home"], ["Reload", "Ctrl R", "F5"], ["Reload everything again", "Ctrl Shift R", "Ctrl F5"], ["Stop loading", "Esc"], ["Find in page", "Ctrl F"], ["Next match", "Ctrl G", "F3"], ["Previous match", "Ctrl Shift G", "Shift F3"],
    ["Zoom in", "Ctrl +"], ["Zoom out", "Ctrl -"], ["Actual size", "Ctrl 0"], ["Print", "Ctrl P"], ["Save page", "Ctrl S"], ["Open a link in a background tab", "Ctrl Click"], ["Developer tools", "F12", "Ctrl Shift I"]],
  ["Dust", ["Add or remove favorite", "Ctrl D"], ["Favorites", "Ctrl Shift O"], ["History", "Ctrl H"], ["Downloads", "Ctrl J"], ["Clear browsing data", "Ctrl Shift Delete"], ["Settings", "Ctrl ,"], ["This list", "F1"]],
];

// Homepage

function tile({ entry, icon }, removable) {
  const open = button("", () => send("open", { url: entry.url }), "open");
  open.title = entry.url;
  const face = el("div", { className: "face" }, icon ? el("img", { src: icon, alt: "" }) : [...entry.title][0]?.toUpperCase() ?? "?");
  open.append(face, el("span", { textContent: entry.title || entry.url }));
  const node = el("div", { className: "tile" }, open);
  if (removable) {
    const remove = button("\uE8BB", () => send("remove", { kind: "favorites", entry }), "icon remove");
    remove.ariaLabel = remove.title = `Remove ${entry.title} from favorites`;
    node.append(remove);
  }
  return node;
}
function showHome({ favorites, frequent }) {
  const sites = $("sites");
  if (!sites) return;
  const tiles = (items, removable) => el("div", { className: "tiles" }, ...items.map(i => tile(i, removable)));
  sites.replaceChildren(el("h2", { textContent: "Favorites" }),
    favorites.length ? tiles(favorites, true) : el("p", { textContent: "Open a site you like and press Ctrl+D or the star to keep it here." }),
    ...(frequent.length ? [el("h2", { textContent: "Frequently visited" }), tiles(frequent, false)] : []));
}
function showClock() {
  const clock = document.querySelector(".clock");
  if (!clock) return;
  const now = new Date();
  clock.textContent = now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  document.querySelector(".date").textContent = now.toLocaleDateString([], { weekday: "long", month: "long", day: "numeric" });
}
setInterval(showClock, 1000);
/** Dust in the light: drawn once, then only moved, so it costs next to nothing. */
function drawMotes() {
  const canvas = $("motes");
  if (!canvas) return;
  const { clientWidth: w, clientHeight: h } = canvas;
  canvas.width = w * devicePixelRatio;
  canvas.height = h * devicePixelRatio;
  const pen = canvas.getContext("2d");
  pen.scale(devicePixelRatio, devicePixelRatio);
  pen.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--mote");
  let seed = 7;
  const random = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  for (let i = 0; i < 220; i++) {
    // A beam from the top right: most motes are near it, and they thin out away from it.
    const along = random(), spread = (random() + random() + random() - 1.5) * 0.75;
    const x = w * (1.02 - along * 0.75 + spread * 0.45), y = h * (along * 1.05 + spread * 0.5 - 0.05);
    pen.globalAlpha = (0.12 + random() * 0.5) * (1 - along * 0.6);
    pen.beginPath();
    pen.arc(x, y, 0.6 + random() ** 4 * 3.6, 0, 7);
    pen.fill();
  }
}
new ResizeObserver(drawMotes).observe($("view"));

function library(title, kind) {
  const list = el("div", { id: "list" });
  const search = el("input", { className: "box", placeholder: `Search ${kind}`, ariaLabel: `Search ${kind}` });
  search.oninput = () => send("library", { kind, query: search.value });
  const sheet = page(title, search, list);
  if (kind === "history") sheet.querySelector(".head").insertBefore(button("Clear history", () => send("clear_history")), sheet.querySelector(".head").lastChild);
  send("library", { kind, query: "" });
  return sheet;
}
function showList({ kind, items }) {
  const list = $("list");
  if (!list || state.view !== kind) return;
  list.replaceChildren(...items.map(item => {
    const open = button("", () => send("open", { url: item.url }), "open");
    const when = kind === "history" ? new Date(item.at * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }) + " · " : "";
    open.append(el("span", { textContent: item.title || item.url }), el("small", { textContent: when + item.url }));
    return el("div", { className: "row" }, open, button("Remove", () => send("remove", { kind, entry: item })));
  }));
  if (!items.length) list.append(el("p", { textContent: "Nothing here." }));
}

function showView() {
  // Rebuild only when something this view shows has changed, so typing in it is not lost.
  const key = JSON.stringify([state.active, state.view, state.private,
    { start: [state.favorites, state.settings.engine, state.settings.frequent, state.dark], insecure: state.address, downloads: state.downloads, settings: state.settings }[state.view]]);
  if (key === shownView) return;
  shownView = key;
  viewSince = performance.now();
  $("view").replaceChildren(...(views[state.view] ? [views[state.view]()].flat() : []));
  if (state.view === "start") { showClock(); drawMotes(); }
}

// Messages from the program

chrome.webview.addEventListener("message", ({ data }) => {
  if (data.type === "list") return showList(data);
  if (data.type === "home") return showHome(data);
  if (data.type === "tab_icon") { tabIcons.set(data.id, data.icon); if (state) showTabs(); return; }
  if (data.type === "focus") { const box = $(data.id); box.focus(); box.select(); return; }
  state = data;
  document.documentElement.classList.toggle("dark", state.dark);
  document.documentElement.classList.toggle("private-window", state.private);
  $("chrome").hidden = state.fullscreen;
  $("star").hidden = !state.can_favorite;
  $("star").classList.toggle("on", state.favorite);
  $("star").textContent = state.favorite ? "\uE735" : "\uE734";
  $("star").ariaLabel = state.favorite ? "Remove from favorites" : "Add to favorites";
  $("star").title = `${$("star").ariaLabel} (Ctrl+D)`;
  $("private").hidden = !state.private;
  $("back").disabled = !state.can_back;
  $("forward").disabled = !state.can_forward;
  $("reload").disabled = state.view !== "web" && state.view !== "crashed";
  $("reload").textContent = state.loading ? "\uE711" : "\uE72C";
  $("reload").ariaLabel = $("reload").title = state.loading ? "Stop" : "Reload";
  $("maximize").textContent = state.maximized ? "\uE923" : "\uE922";
  $("maximize").ariaLabel = state.maximized ? "Restore" : "Maximize";
  $("downloads").classList.toggle("busy", state.downloads.some(d => d.active));
  showAddress();
  showTabs();
  showBars();
  showView();
});
const sendHeight = () => send("chrome_height", { height: Math.round($("chrome").getBoundingClientRect().height * devicePixelRatio) });
new ResizeObserver(sendHeight).observe($("chrome"));
addEventListener("resize", sendHeight); // also when moving to a screen with different scaling
addEventListener("contextmenu", e => { if (!e.target.matches("input")) e.preventDefault(); });
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => { if (!e.target.matches("input")) e.preventDefault(); });
send("ready");
