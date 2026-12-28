"use strict";
// The list of keyboard shortcuts. Every profile keeps its own.
let keyRows = [], keyHints = {}, pressing = "", refusedKey = null;
const fixedKeys = [[tr("Copy, cut, paste"), "Ctrl+C", "Ctrl+X", "Ctrl+V"], [tr("Paste as plain text"), "Ctrl+Shift+V"], [tr("Undo, redo"), "Ctrl+Z", "Ctrl+Y"], [tr("Select all"), "Ctrl+A"], [tr("Go to tab 1 to 8, or the last"), "Ctrl+1", "Ctrl+9"], [tr("Stop loading"), "Esc"], [tr("Task manager"), "Shift+Esc"], [tr("Add www. and .com"), "Ctrl+Enter"], [tr("Open the address in a new tab"), "Alt+Enter"], [tr("Open a link behind this tab"), "Ctrl+Click"]];

/** The tip of a button, with the keys it has now. */
const keyed = text => text.replace(/ \(([^()]+)\)$/, (all, keys) => !(keys in keyHints) ? all : keyHints[keys] ? ` (${keyHints[keys]})` : "");
function setKeys({ rows, hints }) {
  [keyRows, keyHints, pressing, refusedKey] = [rows, hints, "", null];
  for (const node of document.querySelectorAll("#chrome [title], #tools-bar [title]")) {
    if (!node.dataset.tip && / \((Ctrl|Alt|Shift|F\d)[^()]*\)$/.test(node.title)) node.dataset.tip = node.title;
    if (node.dataset.tip) node.title = keyed(node.dataset.tip);
  }
  drawKeys();
}
const caps = text => el("span", { className: "caps" }, ...text.split("+").filter(Boolean).map(k => el("kbd", { textContent: { Left: "\u2190", Right: "\u2192", Up: "\u2191", Down: "\u2193", Plus: "+", Minus: "\u2212" }[k] ?? k })));
function press(name) {
  pressing = name;
  refusedKey = null;
  send("key_listen", { on: !!name });
  drawKeys();
  document.querySelector(name ? ".key.pressing .wait" : `.key[data-name="${CSS.escape(lastKey)}"] .change`)?.focus();
}
let lastKey = "";
function keyRow(row) {
  const { name, label, keys, own } = row, icon = (glyph, title, does) => { const b = button(glyph, does, "icon"); b.title = title; b.ariaLabel = `${title}: ${label}`; return b; };
  const node = el("div", { className: "key" }, el("span", { className: "what", textContent: label }));
  node.dataset.name = name;
  if (pressing === name) {
    node.classList.add("pressing");
    const wait = button(tr("Press the new keys"), () => {}, "wait");
    wait.onkeydown = e => {
      e.preventDefault();
      e.stopPropagation();
      if (["Control", "Shift", "Alt", "Meta", "AltGraph"].includes(e.key)) return;
      if (e.key === "Escape") return press("");
      lastKey = name;
      refusedKey = { key: e.keyCode, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey };
      send("key_set", { name, ...refusedKey });
    };
    wait.onblur = () => setTimeout(() => { if (pressing === name && !node.contains(document.activeElement)) press(""); }, 0);
    node.append(wait, icon("\uE711", tr("Cancel"), () => press("")));
    return node;
  }
  node.append(keys.length ? el("span", { className: "ways" }, ...keys.map(caps)) : el("span", { className: "none", textContent: tr("None") }));
  const change = icon("\uE70F", tr("Change"), () => { lastKey = name; press(name); });
  change.classList.add("change");
  node.append(el("span", { className: "does" }, ...(own ? [icon("\uE7A7", tr("Back to the first keys"), () => send("key_reset", { name }))] : []), ...(keys.length ? [icon("\uE74D", tr("Take the keys away"), () => send("key_clear", { name }))] : []), change));
  return node;
}
/** Someone else has the keys, or nobody can have them. */
function keyRefused({ name, keys, by, why }) {
  const node = document.querySelector(`.key[data-name="${CSS.escape(name)}"]`), wanted = refusedKey;
  if (!node || pressing !== name) return;
  node.querySelector(".refused")?.remove();
  const text = el("span", { className: "refused", role: "alert" }, el("span", { textContent: by ? tr("{0} already means \u201c{1~}\u201d.", keys, by) : why }));
  if (by) text.append(button(tr("Use it here"), () => send("key_set", { name, ...wanted, take: true }), "primary"));
  node.append(text);
}
function drawKeys() {
  const place = document.getElementById("keys");
  if (!place) return;
  const groups = new Map();
  for (const row of keyRows) groups.set(row.group, [...(groups.get(row.group) ?? []), row]);
  const reset = button(tr("Back to the first keys"), () => send("key_reset", {}));
  reset.disabled = !keyRows.some(r => r.own);
  reset.id = "keys-reset";
  place.replaceChildren(...[...groups].flatMap(([title, rows]) => [el("h2", { textContent: title }), el("div", { className: "keys" }, ...rows.map(keyRow))]),
    el("h2", { textContent: tr("Always the same") }), el("div", { className: "keys" }, ...fixedKeys.map(([label, ...ways]) => el("div", { className: "key" }, el("span", { className: "what", textContent: label }), el("span", { className: "ways" }, ...ways.map(caps))))),
    el("div", { className: "actions" }, reset));
}
function keysList() {
  pressing = "";
  queueMicrotask(drawKeys);
  return el("div", { id: "keys" });
}
addEventListener("blur", () => { if (pressing) press(""); });
