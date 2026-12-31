// Tabs beside each other: the line above each page, the gaps to drag, and what a part shows that has no page of its own.

let shownParts = "", partHeld = null, gapHeld = null;

function showParts() {
  const { split } = state, layer = $("parts"), view = $("view"), px = n => `${n / devicePixelRatio}px`;
  layer.hidden = !split;
  document.body.classList.toggle("divided", !!split);
  const own = split?.parts.find(p => p.id === state.active);
  // Our own pages, such as the homepage, stand in their part like any website.
  for (const [side, value] of Object.entries(own ? { left: own.left, top: own.top + split.line, width: own.width, height: own.height - split.line } : { left: null, top: null, width: null, height: null })) view.style[side] = value === null ? "" : px(value);
  if (!split) { shownParts = ""; return layer.replaceChildren(); }
  const key = JSON.stringify([split.stacked, split.parts.map(p => p.id), state.helper]);
  if (key !== shownParts) {
    shownParts = key;
    layer.replaceChildren(...split.parts.map(p => part(p.id)), ...split.parts.slice(1).map((_, i) => gap(i)));
  }
  layer.dataset.stacked = String(split.stacked);
  const nodes = [...layer.querySelectorAll(".part")];
  split.parts.forEach((p, i) => {
    const node = nodes[i], tab = state.tabs.find(t => t.id === p.id);
    for (const side of ["left", "top", "width", "height"]) node.style[side] = px(p[side]);
    node.style.setProperty("--line-height", px(split.line));
    node.classList.toggle("active", p.id === state.active);
    if (!tab) return;
    node.ariaLabel = tab.title;
    node.querySelector(".name").textContent = tab.title;
    const icon = (tab.web && tabIcons.get(tab.id)) || (tab.web ? "\uE774" : "\uE80F"), sign = node.querySelector(".sign");
    sign.classList.toggle("icon", !icon.startsWith("data:"));
    if (sign.dataset.shown !== icon) { sign.dataset.shown = icon; sign.replaceChildren(icon.startsWith("data:") ? el("img", { src: icon, alt: "" }) : icon); }
    node.querySelector(".who-row")?.mark();
    node.querySelector(".waits").hidden = tab.web || p.id === state.active;
  });
  [...layer.querySelectorAll(".gap")].forEach((node, i) => {
    const a = split.parts[i], b = split.parts[i + 1], first = split.stacked || a.left < b.left ? a : b, second = first === a ? b : a;
    Object.assign(node.style, split.stacked ? { left: px(a.left), top: px(a.top + a.height), width: px(a.width), height: px(b.top - a.top - a.height) } : { left: px(first.left + first.width), top: px(a.top), width: px(second.left - first.left - first.width), height: px(a.height) });
    node.ariaOrientation = split.stacked ? "horizontal" : "vertical";
    node.ariaValueNow = String(Math.round(split.shares.slice(0, i + 1).reduce((x, y) => x + y, 0) * 100));
  });
}

function part(id) {
  // Nothing is there yet: it shows where the tab in the hand would go.
  if (id === 0) return el("section", { className: "part free" }, el("p", { textContent: tr("Let go to show it here") }));
  const small = (glyph, label, does) => { const b = el("button", { className: "icon", textContent: glyph, title: label, onclick: does }); b.ariaLabel = label; return b; };
  // Above an assistant stand the others, so that one press changes to them.
  const helper = id === state.helper;
  const line = el("div", { className: `part-line${helper ? " helper" : ""}` }, el("span", { className: "sign icon", ariaHidden: "true" }), el("span", { className: "name", dir: "auto", hidden: helper }),
    ...(helper ? [whoRow(), small("\uE8A7", tr("Open assistant as a full page"), () => { send("parts", { do: "leave", tab: id }); send("select_tab", { id }); })] : [small("\uE7A0", tr("Side by side, or one below the other"), () => { send("select_tab", { id }); send("parts", { do: "turn" }); }),
    small("\uE8A7", tr("Take out of split view"), () => send("parts", { do: "leave", tab: id }))]),
    small("\uE711", tr("Close tab"), () => send("close_tab", { id })));
  line.onpointerdown = e => {
    if (e.button !== 0 || e.target.closest("button")) return;
    line.setPointerCapture(e.pointerId);
    partHeld = { id, line, x: e.clientX, y: e.clientY, live: false, over: null };
    send("select_tab", { id });
  };
  line.onpointermove = movePart;
  line.onpointerup = line.onpointercancel = dropPart;
  line.oncontextmenu = e => { e.preventDefault(); send("tab_menu", { id, ...at(e) }); };
  const node = el("section", { className: "part" }, line, el("button", { className: "waits", textContent: tr("Go on here"), onclick: () => send("select_tab", { id }) }));
  node.dataset.part = id;
  return node;
}

function movePart(e) {
  const h = partHeld;
  if (!h) return;
  if (!h.live && Math.hypot(e.clientX - h.x, e.clientY - h.y) < 6) return;
  h.live = true;
  const layer = $("parts"), inside = node => { const r = node.getBoundingClientRect(); return e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom; };
  layer.classList.add("sorting");
  const over = [...layer.querySelectorAll("[data-part]")].find(inside) ?? null;
  for (const node of layer.querySelectorAll("[data-part]")) { node.classList.toggle("held", Number(node.dataset.part) === h.id); node.classList.toggle("aimed", node === over && Number(node.dataset.part) !== h.id); }
  h.over = over;
  // Out of the window: it becomes a window of its own, and the mouse goes on holding it.
  if (e.clientX < -20 || e.clientY < -20 || e.clientX > innerWidth + 20 || e.clientY > innerHeight + 20) {
    endPart();
    send("tear_tab", { id: h.id, x: Math.round(60 * devicePixelRatio), y: Math.round(20 * devicePixelRatio) });
  }
}
function endPart() {
  partHeld = null;
  $("parts").classList.remove("sorting");
  for (const node of $("parts").querySelectorAll(".held, .aimed")) node.classList.remove("held", "aimed");
}
function dropPart(e) {
  const h = partHeld;
  if (!h) return;
  endPart();
  const to = h.over ? state.split?.parts.findIndex(p => p.id === Number(h.over.dataset.part)) ?? -1 : -1;
  if (h.live && e.type === "pointerup" && to >= 0 && Number(h.over.dataset.part) !== h.id) send("parts", { do: "swap", tab: h.id, to });
}

function gap(i) {
  const node = el("div", { className: "gap", role: "separator", tabIndex: 0, ariaLabel: tr("Change the size of the parts") });
  let wanted = null;
  const share = by => {
    const { split } = state, shares = [...split.shares], both = shares[i] + shares[i + 1];
    shares[i] = Math.min(both - .12, Math.max(.12, by(shares[i], both)));
    shares[i + 1] = both - shares[i];
    if (!wanted) requestAnimationFrame(() => { send("parts", { do: "shares", shares: wanted }); wanted = null; });
    wanted = shares;
  };
  node.onpointerdown = e => { if (e.button === 0) { node.setPointerCapture(e.pointerId); node.classList.add("live"); } };
  node.onpointerup = node.onpointercancel = () => node.classList.remove("live");
  node.onpointermove = e => {
    if (!node.hasPointerCapture(e.pointerId) || !state.split) return;
    const nodes = [...$("parts").querySelectorAll(".part")], a = nodes[i].getBoundingClientRect(), b = nodes[i + 1].getBoundingClientRect();
    const far = state.split.stacked ? (e.clientY - a.top) / (b.bottom - a.top) : RTL ? (a.right - e.clientX) / (a.right - b.left) : (e.clientX - a.left) / (b.right - a.left);
    share((_, both) => far * both);
  };
  // Twice on it makes all of them even.
  node.ondblclick = () => send("parts", { do: "shares", shares: state.split.shares.map(() => 1) });
  node.onkeydown = e => {
    const step = { ArrowLeft: -WAY, ArrowRight: WAY, ArrowUp: -1, ArrowDown: 1 }[e.key];
    if (!step || ["ArrowUp", "ArrowDown"].includes(e.key) !== state.split.stacked) return;
    e.preventDefault();
    share(now => now + step * .04);
  };
  return node;
}
