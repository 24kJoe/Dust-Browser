"use strict";
const root = document.getElementById("root"), send = (cmd, more = {}) => chrome.webview.postMessage({ cmd, ...more });
const el = (tag, props = {}, ...children) => { const node = Object.assign(document.createElement(tag), props); node.append(...children); return node; };
const cards = new Map();
function leave(id, cmd) {
  const node = cards.get(id);
  if (!node || node.classList.contains("leaves")) return;
  node.classList.add("leaves");
  setTimeout(() => send(cmd, { id }), 140);
}
function make({ id, host, own, icon, title, body, stay }) {
  const small = (glyph, label, cmd) => { const b = el("button", { className: "icon", textContent: glyph, title: label, onclick: e => { e.stopPropagation(); leave(id, cmd); } }); b.ariaLabel = label; return b; };
  const from = el("span", { className: "from icon", ariaHidden: "true" }, own ? "\uEA8F" : icon ? el("img", { src: icon, alt: "" }) : "\uE774");
  const node = el("section", { className: "notice", onclick: () => leave(id, "open") }, from,
    el("button", { className: "said" }, el("span", { className: "host", dir: "ltr", textContent: host }), el("b", { dir: "auto", textContent: title }), ...(body ? [el("p", { dir: "auto", textContent: body })] : [])),
    el("div", { className: "does" }, ...(own ? [] : [small("\uE7ED", tr("Turn off notifications from {0}", host), "off")]), small("\uE711", tr("Close"), "close")));
  // One that asks for it stays until something is done with it. The line stands still while the mouse is here.
  if (!stay) { const line = el("i", { className: "left" }); line.onanimationend = e => { e.stopPropagation(); leave(id, "close"); }; node.append(line); }
  return node;
}
const measure = () => { const r = root.getBoundingClientRect(); send("size", { width: Math.ceil(r.width * devicePixelRatio), height: Math.ceil(r.height * devicePixelRatio) }); };
chrome.webview.addEventListener("message", ({ data }) => {
  if (data.type !== "notices") return;
  paint(data);
  for (const id of cards.keys()) if (!data.cards.some(c => c.id === id)) cards.delete(id);
  for (const c of data.cards) if (!cards.has(c.id)) cards.set(c.id, make(c));
  // A node that is there already is not put in again: that would begin its time anew.
  const wanted = (data.top ? data.cards : data.cards.toReversed()).map(c => cards.get(c.id));
  for (const node of [...root.children]) if (!wanted.includes(node)) node.remove();
  wanted.forEach((node, i) => { if (root.children[i] !== node) root.insertBefore(node, root.children[i] ?? null); });
  if (data.more) root.append(el("div", { className: "many" }, el("span", { textContent: tr("{0} more", data.more) }), el("button", { textContent: tr("Close all"), onclick: () => send("close_all") })));
  measure();
});
addEventListener("resize", measure);
addEventListener("contextmenu", e => e.preventDefault());
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => e.preventDefault());
send("ready");
