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
$("menu").onclick = e => {
  const r = e.currentTarget.getBoundingClientRect();
  send("menu", { x: Math.round(r.left * devicePixelRatio), y: Math.round(r.bottom * devicePixelRatio) });
};
$("address-form").onsubmit = e => {
  e.preventDefault();
  const text = $("address").value.trim();
  if (text) { $("address").blur(); send("go", { text }); }
};
$("address").onfocus = () => { $("address").value = state.address; $("address").select(); };
$("address").onblur = () => showAddress();
$("address").onkeydown = e => { if (e.key === "Escape") { $("address").blur(); send("focus_page"); } };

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
function showTabs() {
  const bar = $("tabs");
  bar.hidden = state.tabs.length < 2;
  bar.replaceChildren(...state.tabs.map(tab => {
    const close = button("\uE8BB", e => { e.stopPropagation(); send("close_tab", { id: tab.id }); }, "icon");
    close.ariaLabel = `Close ${tab.title}`;
    const node = el("div", { className: tab.loading ? "tab loading" : "tab", title: tab.title, tabIndex: 0 },
      close, el("span", { textContent: tab.title }));
    node.role = "tab";
    node.ariaSelected = String(tab.id === state.active);
    node.onpointerdown = e => {
      if (e.button !== 0 || e.target === close) return;
      dragging = tab.id;
      if (tab.id !== state.active) send("select_tab", { id: tab.id });
    };
    node.onauxclick = e => { if (e.button === 1) send("close_tab", { id: tab.id }); };
    node.onkeydown = e => { if (e.key === "Enter" && e.target === node) send("select_tab", { id: tab.id }); };
    return node;
  }));
}
addEventListener("pointermove", e => {
  if (dragging === null || !(e.buttons & 1)) { dragging = null; return; }
  const bar = $("tabs").getBoundingClientRect();
  const count = state.tabs.length;
  const to = Math.max(0, Math.min(count - 1, Math.floor((e.clientX - bar.left) / (bar.width / count))));
  if (state.tabs.findIndex(t => t.id === dragging) !== to) send("move_tab", { id: dragging, to });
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
    const input = el("input", { className: "box", placeholder: "Search or enter website name", ariaLabel: "Search or enter website name", autocomplete: "off", spellcheck: false });
    const form = el("form", {}, input);
    form.onsubmit = e => { e.preventDefault(); if (input.value.trim()) send("go", { text: input.value }); };
    const sheet = el("section", { className: "sheet start" });
    if (state.private) sheet.append(el("h1", { textContent: "Private window" }),
      el("p", { textContent: "This window doesn't keep history or cookies once all private windows are closed. Websites, your network and your internet provider can still see your visits, and downloaded files stay on this computer." }));
    sheet.append(form, el("h2", { textContent: "Favorites" }));
    sheet.append(state.favorites.length
      ? el("div", { className: "favorites" }, ...state.favorites.map(f => {
          const b = button("", () => send("open", { url: f.url }), "favorite");
          b.title = f.url;
          b.append(el("b", { textContent: [...f.title][0]?.toUpperCase() ?? "?" }), el("span", { textContent: f.title }));
          return b;
        }))
      : el("p", { textContent: "Press Ctrl+D on any page to add it here." }));
    return sheet;
  },
  insecure() {
    const actions = el("div", { className: "actions" }, button("Go back", () => send("insecure_back"), "primary"),
      button("Continue anyway", () => { if (performance.now() - viewSince > SETTLE_MS) send("insecure_continue", { url: state.address }); }));
    return el("section", { className: "sheet start" }, el("h1", { textContent: "This connection isn't secure" }),
      el("p", { textContent: `${state.host} couldn't be opened over a secure connection. Other people on your network could read or change what you see and type there.` }), actions);
  },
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
      el("h2", { textContent: "Privacy" }),
      el("p", { textContent: "Clearing removes your history, cookies and saved website files. You will be signed out of websites. Favorites stay." }),
      button("Clear browsing data", () => send("clear_data"), "primary"),
      el("h2", { textContent: "About" }),
      el("p", { textContent: `Browser ${s.version}, using Microsoft Edge WebView2 ${s.engine_version}.` }));
  },
};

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
    { start: state.favorites, insecure: state.address, downloads: state.downloads, settings: state.settings }[state.view]]);
  if (key === shownView) return;
  shownView = key;
  viewSince = performance.now();
  $("view").replaceChildren(...(views[state.view] ? [views[state.view]()] : []));
}

// Messages from the program

chrome.webview.addEventListener("message", ({ data }) => {
  if (data.type === "list") return showList(data);
  if (data.type === "focus") { const box = $(data.id); box.focus(); box.select(); return; }
  state = data;
  document.documentElement.classList.toggle("dark", state.dark);
  $("chrome").hidden = state.fullscreen;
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
new ResizeObserver(() => send("chrome_height", { height: Math.round($("chrome").getBoundingClientRect().height * devicePixelRatio) })).observe($("chrome"));
addEventListener("contextmenu", e => { if (!e.target.matches("input")) e.preventDefault(); });
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => { if (!e.target.matches("input")) e.preventDefault(); });
send("ready");
