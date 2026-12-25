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

const calm = matchMedia("(prefers-reduced-motion: reduce)");
/** Runs an animation of transform and opacity only, which never makes the page measure itself again.
    People who asked Windows for less movement get the fades without the movement. */
const play = (node, frames, duration) => {
  if (calm.matches) frames = frames.map(({ transform, ...rest }) => rest);
  if (!frames.some(f => Object.keys(f).length)) return null;
  return node.animate(frames, { duration, easing: "cubic-bezier(.23, 1, .32, 1)" });
};
// What is opened from the keyboard, all day long, appears at once.
let clickedAt = -Infinity;
addEventListener("pointerdown", () => { clickedAt = performance.now(); }, true);
const byMouse = () => performance.now() - clickedAt < 600;

let state = null;
let shownView = "", shownPlace = "";

// Toolbar

for (const [id, cmd] of Object.entries({
  back: "back", forward: "forward", "new-tab": "new_tab",
  minimize: "minimize", maximize: "maximize", close: "close",
})) $(id).onclick = () => send(cmd);

// Focus mode: what it is for and how long it still lasts, in place of the other tabs.

for (const id of ["leave-focus", "over-leave"]) $(id).onclick = () => send("shortcut", { name: "focus_mode" });
$("focus-chip").onclick = () => { const r = $("focus-chip").getBoundingClientRect(); send("focus_menu", { x: Math.round((RTL ? r.right : r.left) * devicePixelRatio), y: Math.round((r.bottom + 6) * devicePixelRatio) }); };
$("over-more").onclick = () => send("focus_more", { minutes: 5 });
for (const answer of ["stay", "later", "allow"]) $(`stray-${answer}`).onclick = () => send("focus_stray", { answer });
let refusedTimer = 0, focusTimer = 0;
function showRefused(text) {
  clearTimeout(refusedTimer);
  $("focus-chip").classList.toggle("refused", !!text);
  if (text) { $("focus-text").textContent = text; refusedTimer = setTimeout(showRefused, 3000, ""); }
  else if (state?.focus) showFocus();
}
function showFocus() {
  clearTimeout(focusTimer);
  const { focus } = state;
  $("focus-bar").hidden = !focus;
  $("stray").hidden = !focus?.strayed;
  $("over").hidden = !focus?.over;
  if (!focus) return;
  if (focus.strayed) $("stray-text").textContent = tr("{0} is outside this focus session.", focus.strayed);
  const waits = focus.later ? " " + (focus.later === 1 ? tr("The link you saved opens when you finish.") : tr("The {0} links you saved open when you finish.", focus.later)) : "";
  if (focus.over) $("over-text").textContent = (focus.goal ? tr("Time is up for \"{0}\". A short break helps before you go on.", focus.goal) : tr("Time is up. A short break helps before you go on.")) + waits;
  if ($("focus-chip").classList.contains("refused")) return;
  const left = focus.ends && !focus.over ? focus.ends - Date.now() : 0;
  $("focus-text").textContent = [focus.goal || tr("Focus"), focus.over ? tr("time is up") : focus.ends ? timeLeft(focus.ends) : "", focus.later ? tr("{0} for later", focus.later) : ""].filter(Boolean).join(" · ");
  // Wakes only when the text changes: once a minute, and every second in the last one.
  if (left > 0) focusTimer = setTimeout(showFocus, left > 61000 ? (left - 60000) % 60000 + 50 : 1000);
}

$("reload").onclick = () => send(state.loading ? "stop" : "reload");
/** The bottom corner of a button at its end, where its menu hangs. */
const below = node => {
  const r = node.getBoundingClientRect();
  return { x: Math.round((RTL ? r.left : r.right) * devicePixelRatio), y: Math.round((r.bottom + 4) * devicePixelRatio) };
};
$("reader").onclick = () => send("shortcut", { name: "reader" });
$("menu").onclick = e => send("menu", below(e.currentTarget));
$("security").onclick = () => { const r = $("security").getBoundingClientRect(); send("site_menu", { x: Math.round((RTL ? r.right + 4 : r.left - 4) * devicePixelRatio), y: Math.round((r.bottom + 6) * devicePixelRatio) }); };
$("home").onclick = () => send("shortcut", { name: "home" });
$("star").onclick = () => {
  send("shortcut", { name: "favorite" });
  play($("star"), [{ transform: "scale(1)" }, { transform: "scale(1.25)" }, { transform: "scale(1)" }], 240);
};
$("address-form").onsubmit = e => {
  e.preventDefault();
  const text = $("address").value.trim();
  if (text) { $("address").blur(); send("go", { text }); }
};
$("address").onfocus = () => { $("address").value = state.address; $("address").select(); };
$("address").onblur = () => showAddress();
offer($("address"), $("address-form"));
$("address").onkeydown = e => {
  if (e.key === "Escape") { $("address").blur(); send("focus_page"); }
  submitKeys(e, $("address"));
};
/** Offers pages below a box while someone types in it. The list is drawn in the popup; the keyboard stays here. */
let offered = null;
function offer(box, around) {
  const close = () => { if (offered) { offered = null; send("suggest_close"); } };
  box.addEventListener("input", e => {
    if (e.isComposing) return;
    if (!box.value.trim()) return close();
    const r = around.getBoundingClientRect(), px = n => Math.round(n * devicePixelRatio);
    offered = { box, typed: box.value, fills: [box.value], at: 0 };
    send("suggest", { text: box.value, x: px(r.left), y: px(r.bottom + 6), width: px(r.width) });
  });
  box.addEventListener("keydown", e => {
    if (offered?.box !== box) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = offered.fills.length;
      offered.at = (offered.at + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
      box.value = offered.fills[offered.at];
      send("suggest_mark", { index: offered.at });
    } else if (e.key === "Enter" && offered.at && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      const index = offered.at;
      offered = null;
      send("suggest_pick", { index });
      box.blur();
    } else if (e.key === "Enter" || e.key === "Escape") close();
  }, true);
  // Later, so that a click on a suggestion arrives first.
  box.addEventListener("blur", () => setTimeout(() => { if (offered?.box === box && (document.activeElement !== box || !document.hasFocus())) close(); }, 200));
}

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
  if (!(document.hasFocus() && document.activeElement === $("address"))) {
    $("address").value = state.search ? `${state.search.words} \u2013 ${state.search.engine}` : state.look.full_address ? state.address : state.host;
    $("address").scrollLeft = 0; // the site first, whatever was read of it before
  }
  $("address").title = state.address;
  const security = $("security");
  const [icon, label] = {
    secure: ["\uE72E", tr("Secure connection")], insecure: [tr("Not secure"), tr("Not secure")],
    local: ["\uE7F8", tr("On this computer")], none: ["\uE721", tr("Search")],
  }[state.security];
  security.textContent = icon;
  security.ariaLabel = security.title = label;
  security.className = state.security === "insecure" ? "insecure" : `icon ${state.security}`;
  security.disabled = state.view !== "web" || state.security === "none";
  if (!security.disabled) security.title = tr("{0~}. Click for what this site may do", label);
}

// Tabs

let drag = null;
let shownActive = null, shownOrder = null;
const tabNodes = new Map(); // kept between updates, so a click is never lost to a redraw
const tabIcons = new Map();

/** Where the mouse is, in screen pixels inside the window. */
const at = e => ({ x: Math.round(e.clientX * devicePixelRatio), y: Math.round(e.clientY * devicePixelRatio) });

function makeTab(id) {
  const icon = el("span", { className: "site" });
  const name = el("span", { className: "name", dir: "auto" });
  const sound = button("", e => { e.stopPropagation(); send("tab_action", { id, action: "mute" }); }, "icon sound");
  const close = button("\uE8BB", e => { e.stopPropagation(); send("close_tab", { id }); }, "icon close");
  const chip = button("", e => { e.stopPropagation(); send("fold_group", { group: tabNodes.get(id).group }); }, "chip");
  chip.oncontextmenu = e => { e.stopPropagation(); e.preventDefault(); send("group_menu", { group: tabNodes.get(id).group, ...at(e) }); };
  const node = el("div", { tabIndex: 0 }, chip, icon, name, sound, close);
  node.role = "tab";
  node.onpointerdown = e => {
    if (e.button !== 0 || e.target === close || e.target === sound || e.target === chip) return;
    drag = { id, node, startX: e.clientX, startY: e.clientY, x: along(e.clientX), grab: along(e.clientX) - startOf(node), live: false };
    node.setPointerCapture(e.pointerId); // keeps the drag going outside the window
    if (id !== state.active) send("select_tab", { id });
  };
  node.onauxclick = e => { if (e.button === 1) send("close_tab", { id }); };
  node.onmousedown = e => { if (e.button === 1) e.preventDefault(); };
  node.oncontextmenu = e => send("tab_menu", { id, ...at(e) });
  node.onkeydown = e => { if (e.key === "Enter" && e.target === node) send("select_tab", { id }); };
  return { node, icon, name, sound, close, chip, group: null, shownIcon: null };
}
const groupOf = tab => state.groups.find(g => g.id === tab.group);
const orderOf = tabs => tabs.map(t => `${t.id}${t.pinned ? "p" : ""}${t.group ?? ""}${groupOf(t)?.folded ? "f" : ""}${groupOf(t)?.away ? "a" : ""}`).join();
/** The tabs that are in the row. The ones of groups that were put away come after them. */
const inRow = () => state.tabs.filter(t => !groupOf(t)?.away);
/** Where every tab is in the row, counted from where the row starts. */
const boxesOf = () => state.tabs.map(t => { const { offsetLeft, offsetWidth: width } = tabNodes.get(t.id).node; return { left: RTL ? $("tabs").clientWidth - offsetLeft - width : offsetLeft, width }; });
const scrolled = () => Math.abs($("tabs").scrollLeft);

/** The tab fades where it was, outside the row, while the others close the gap. */
function removeTab(id, box) {
  const { node } = tabNodes.get(id);
  tabNodes.delete(id);
  tabIcons.delete(id);
  Object.assign(node.style, box);
  node.className = "closing " + node.className;
  node.removeAttribute("aria-selected");
  node.role = "presentation";
  play(node, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.95)" }], 140).onfinish = () => node.remove();
}

function showTabs() {
  const bar = $("tabs");
  const order = orderOf(state.tabs);
  const moved = order !== shownOrder || drag?.done;
  // Tabs were added, closed or moved by something else, so a drag no longer fits.
  if (drag?.live && moved) drag = null;
  const before = new Map();
  if (moved) {
    // Where every tab is right now, also halfway through an earlier slide or in the hand.
    const row = startOf(bar) - scrolled();
    const widths = new Map();
    for (const [id, { node }] of tabNodes) { before.set(id, startOf(node)); widths.set(id, node.offsetWidth); }
    bar.classList.remove("sorting");
    for (const t of tabNodes.values()) { t.node.style.transform = ""; t.slide?.cancel(); }
    for (const id of [...tabNodes.keys()]) if (!state.tabs.some(t => t.id === id)) {
      removeTab(id, { left: `${before.get(id) - row}px`, width: `${widths.get(id)}px` });
      before.delete(id);
    }
  }
  const added = [];
  let next = bar.firstElementChild, lastGroup = null;
  for (const tab of state.tabs) {
    if (!tabNodes.has(tab.id)) { tabNodes.set(tab.id, makeTab(tab.id)); added.push(tab.id); }
    const t = tabNodes.get(tab.id);
    while (next?.classList.contains("closing")) next = next.nextElementSibling;
    if (next === t.node) next = next.nextElementSibling; else bar.insertBefore(t.node, next);
    const group = groupOf(tab), first = group && group.id !== lastGroup;
    lastGroup = group?.id ?? null;
    t.group = tab.group;
    t.chip.hidden = !first || group.away;
    if (first) {
      t.chip.textContent = group.name;
      t.chip.title = t.chip.ariaLabel = tr(group.folded ? "{0}: show its tabs" : "{0}: fold its tabs", group.name || tr("Group"));
      t.chip.ariaExpanded = String(!group.folded);
    }
    if (group) t.node.dataset.color = group.color; else delete t.node.dataset.color;
    t.node.className = `tab${group ? " grouped" : ""}${group?.folded ? first && !group.away ? " name-only" : " folded" : ""}${tab.loading ? " loading" : ""}${tab.pinned ? " pinned" : ""}${tab.asleep ? " asleep" : ""}${drag?.live && drag.id === tab.id ? " dragging" : ""}`;
    t.node.ariaLabel = tab.title;
    t.node.title = tab.asleep ? `${tab.title}\n${tr("Sleeping to save memory")}` : tab.title;
    t.node.ariaSelected = String(tab.id === state.active);
    t.name.textContent = tab.title;
    t.close.ariaLabel = tr("Close {0}", tab.title);
    t.sound.hidden = !tab.playing && !tab.muted;
    t.sound.textContent = tab.muted ? "\uE74F" : "\uE767";
    t.sound.ariaLabel = t.sound.title = tab.muted ? tr("Unmute") : tr("Mute");
    const icon = (tab.web && tabIcons.get(tab.id)) || (tab.web ? "\uE774" : "\uE80F");
    if (icon !== t.shownIcon) {
      t.shownIcon = icon;
      t.icon.classList.toggle("icon", !icon.startsWith("data:"));
      t.icon.replaceChildren(icon.startsWith("data:") ? el("img", { src: icon, alt: "" }) : icon);
    }
  }
  const active = tabNodes.get(state.active)?.node;
  if (shownActive !== state.active && !drag?.live) { shownActive = state.active; active?.scrollIntoView({ inline: "nearest", block: "nearest" }); }
  if (moved && shownOrder !== null) {
    for (const id of added) play(tabNodes.get(id).node, [{ opacity: 0, transform: `translateX(${-14 * WAY}px) scale(.95)` }, { opacity: 1, transform: "none" }], 180);
    // Slide every other tab from where it was to its new place. All are measured first, then all are moved.
    const slides = [...before].map(([id, left]) => [tabNodes.get(id), left - startOf(tabNodes.get(id).node)]);
    for (const [t, by] of slides) if (Math.abs(by) > 0.5) t.slide = play(t.node, [{ transform: `translateX(${by * WAY}px)` }, { transform: "none" }], 180);
  }
  shownOrder = order;
}
$("tabs").onwheel = e => { $("tabs").scrollLeft += e.deltaY * WAY || e.deltaX; };

// Dragging a tab: it follows the mouse along the row, and leaves the window when pulled away from it.

function startDrag() {
  const bar = $("tabs");
  const from = state.tabs.findIndex(t => t.id === drag.id);
  const boxes = boxesOf();
  // Pinned tabs stay among the pinned ones, and the others after them.
  const pinned = state.tabs.filter(t => t.pinned).length;
  const [first, last] = state.tabs[from].pinned ? [0, pinned - 1] : [pinned, inRow().length - 1];
  Object.assign(drag, { live: true, from, to: from, boxes, first, last });
  for (const t of tabNodes.values()) t.slide?.cancel(); // a tab can be caught while it still slides
  bar.classList.add("sorting");
  drag.node.classList.add("dragging");
  requestAnimationFrame(scrollAtEdges);
}
function moveDrag() {
  const { boxes, from, first, last } = drag;
  const box = boxes[from], end = boxes[last].left + boxes[last].width - box.width;
  const left = Math.max(boxes[first].left, Math.min(end, drag.x - drag.grab - startOf($("tabs")) + scrolled()));
  // A folded group is only as wide as its name, so it takes a longer way to get past it than onto it.
  const middle = (i, way) => {
    if (!groupOf(state.tabs[i])?.folded) return boxes[i].left + boxes[i].width / 2;
    const name = boxes[state.tabs.findIndex(t => t.group === state.tabs[i].group)];
    return way > 0 ? name.left + name.width + 40 : name.left - 40;
  };
  let to = from;
  while (to < last && left + box.width > middle(to + 1, 1)) to++;
  while (to > first && left < middle(to - 1, -1)) to--;
  drag.to = to;
  // Between two tabs of one group it belongs there. Next to a group, leaning on it joins and leaning away leaves.
  const others = inRow().filter(t => t.id !== drag.id), own = state.tabs[from].group ?? null;
  const before = others[to - 1]?.group ?? null, after = others[to]?.group ?? null;
  const place = to > from ? boxes[to].left + boxes[to].width - box.width : boxes[to].left;
  const lean = drag.x - drag.grab - startOf($("tabs")) + scrolled() - place;
  drag.group = state.tabs[from].pinned ? null : before === after ? before : lean < -12 ? before : lean > 12 ? after : own === before || own === after ? own : null;
  const color = state.groups.find(g => g.id === drag.group)?.color;
  drag.node.classList.toggle("grouped", !!color);
  if (color) drag.node.dataset.color = color; else delete drag.node.dataset.color;
  state.tabs.forEach((t, i) => {
    const by = i === from ? left - box.left : i > from && i <= to ? -box.width - 2 : i < from && i >= to ? box.width + 2 : 0;
    tabNodes.get(t.id).node.style.transform = by ? `translateX(${by * WAY}px)` : "";
  });
}
function scrollAtEdges() {
  if (!drag?.live) return;
  const bar = $("tabs"), left = startOf(bar), right = left + bar.offsetWidth, was = bar.scrollLeft;
  if (drag.x < left + 30) bar.scrollLeft -= 8 * WAY;
  if (drag.x > right - 30) bar.scrollLeft += 8 * WAY;
  if (bar.scrollLeft !== was) moveDrag();
  requestAnimationFrame(scrollAtEdges);
}
function endDrag() {
  if (!drag) return;
  const { live, id, from, to, group, onto } = drag;
  if (!live) { drag = null; return; }
  if (onto) {
    onto.classList.remove("aimed");
    drag = { done: true };
    showTabs();
    drag = null;
    return send("kept_take", { group: Number(onto.dataset.group), id });
  }
  if (group !== undefined && (to !== from || group !== (state.tabs[from].group ?? null))) {
    state.tabs[from].group = group;
    state.tabs.splice(to, 0, ...state.tabs.splice(from, 1));
    send("move_tab", { id, to, group: group ?? -1 });
  }
  drag = { done: true };
  showTabs();
  drag = null;
}
addEventListener("pointermove", e => {
  if (!drag) return;
  if (!(e.buttons & 1)) return endDrag();
  drag.x = along(e.clientX);
  const row = $("strip").getBoundingClientRect();
  const alone = inRow().length === 1;
  if (!drag.live && Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) < 5) return;
  // Groups in the bookmarks bar take a tab too, so on its way there it stays in the window.
  const groups = !alone && !$("bookmarks").hidden && $("kept").children.length ? $("bookmarks").getBoundingClientRect() : null;
  const onto = groups && e.clientY >= groups.top ? document.elementsFromPoint(e.clientX, e.clientY).map(n => n.closest("#kept button")).find(Boolean) : null;
  if (onto !== drag.onto) { drag.onto?.classList.remove("aimed"); onto?.classList.add("aimed"); drag.onto = onto; }
  if (alone || e.clientY < row.top - 30 || e.clientY > (groups ? groups.bottom + 8 : row.bottom + 30) || e.clientX < -30 || e.clientX > innerWidth + 30) {
    const { id, grab, startY } = drag;
    drag.onto = null;
    if (drag.live) { drag.to = drag.from; drag.group = undefined; endDrag(); }
    drag = null;
    // Where the mouse will hold the new window: on its first tab.
    send("tear_tab", { id, x: Math.round(along(8 + grab) * devicePixelRatio), y: Math.round(startY * devicePixelRatio) });
    return;
  }
  if (!drag.live) startDrag();
  moveDrag();
});
addEventListener("pointerup", endDrag);
for (const name of ["pointercancel", "blur"]) addEventListener(name, () => { drag?.onto?.classList.remove("aimed"); if (drag) drag.onto = null; endDrag(); });

/** Shows where a tab from another window would go while it is held over this row. */
function showIncoming({ x, title, icon, web }) {
  const bar = $("tabs");
  let ghost = $("incoming");
  if (x === null) {
    ghost?.remove();
    bar.classList.remove("sorting");
    bar.style.paddingInlineEnd = "";
    for (const t of tabNodes.values()) t.node.style.transform = "";
    return;
  }
  if (!ghost) {
    const image = icon ? el("img", { src: icon, alt: "" }) : web ? "\uE774" : "\uE80F";
    ghost = el("div", { id: "incoming", className: "tab", ariaHidden: "true" }, el("span", { className: icon ? "site" : "site icon" }, image), el("span", { className: "name", dir: "auto", textContent: title }));
    bar.append(ghost);
    bar.classList.add("sorting");
  }
  const boxes = boxesOf().slice(0, inRow().length);
  const width = Math.min(200, boxes.at(-1).width), at = along(x / devicePixelRatio) - startOf(bar) + scrolled();
  const pinned = state.tabs.filter(t => t.pinned).length;
  const to = Math.max(pinned, boxes.filter(b => b.left + b.width / 2 < at).length);
  bar.style.paddingInlineEnd = `${width + 2}px`;
  ghost.style.width = `${width}px`;
  ghost.style.insetInlineStart = `${to < boxes.length ? boxes[to].left : boxes.at(-1).left + boxes.at(-1).width + 2}px`;
  state.tabs.forEach((t, i) => { tabNodes.get(t.id).node.style.transform = i < to ? "" : `translateX(${(width + 2) * WAY}px)`; });
}

/** A tab dropped here from another window goes where the mouse was. */
function placeTab(id, x) {
  const others = inRow().filter(t => t.id !== id);
  const to = others.filter(t => { const r = tabNodes.get(t.id).node.getBoundingClientRect(); return (r.left + r.width / 2 - x) * WAY < 0; }).length;
  const over = others.find(t => { const r = tabNodes.get(t.id).node.getBoundingClientRect(); return x >= r.left && x < r.right; });
  send("move_tab", { id, to, ...(over?.group != null ? { group: over.group } : {}) });
}

// Questions and find

// A click aimed at the page must not land on a question that has only just appeared.
const SETTLE_MS = 500;
let noticeTimer = 0;
let promptId = null, promptSince = 0, viewSince = 0;
const answer = (allow, always = false) => { if (state.prompt && performance.now() - promptSince > SETTLE_MS) send("answer", { id: state.prompt.id, allow, always }); };
$("allow").onclick = () => answer(true);
$("deny").onclick = () => answer(false);
$("always").onclick = () => answer(true, true);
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
    $("always").hidden = !state.prompt.always;
    $("always").textContent = state.prompt.always ?? "";
  }
  showBlocked();
  $("trap").hidden = !state.trap;
  $("trap-command").textContent = state.trap ?? "";
  $("find").hidden = !state.find;
  if (state.find) $("find-count").textContent = !state.find.text ? "" : state.find.count ? tr("{0} of {1}", state.find.index, state.find.count) : tr("No matches");
  else $("find-text").value = "";
  if (state.notice !== $("notice").textContent) {
    clearTimeout(noticeTimer);
    if (state.notice) noticeTimer = setTimeout(send, 6000, "notice_done");
  }
  $("notice").hidden = !state.notice;
  $("notice").textContent = state.notice;
}

/** The engine wants proof that no robot is searching. The other engines rarely do, so the same words can go there. */
$("trap-leave").onclick = () => { send("trap", { keep: false }); if (state.can_back) send("back"); else send("close_tab", { id: state.active }); };
$("trap-stay").onclick = () => send("trap", { keep: false });
$("trap-keep").onclick = () => send("trap", { keep: true });
let shownBlocked = "";
function showBlocked() {
  const { blocked, settings, private: hidden } = state, key = JSON.stringify([blocked, hidden, settings.private_engine]);
  $("blocked").hidden = !blocked;
  if (!blocked || key === shownBlocked) return;
  shownBlocked = key;
  $("blocked-text").textContent = tr("Google asks for this check when a network or a new private window looks unusual to it. You can search elsewhere instead:");
  const others = settings.engines.filter(e => e !== "Google").sort((a, b) => (b === "DuckDuckGo") - (a === "DuckDuckGo"));
  $("blocked-ways").replaceChildren(...others.map(name => button(name, () => send("search_elsewhere", { name }))),
    ...(hidden && !settings.private_engine ? [button(tr("Always use DuckDuckGo in private windows"), () => { send("set_private_search", { name: "DuckDuckGo" }); send("search_elsewhere", { name: "DuckDuckGo" }); })] : []));
}

// Our own pages

const page = (title, ...children) => {
  const done = button(tr("Done"), () => send("close_view"));
  return el("section", { className: "sheet" }, el("div", { className: "head" }, el("h1", { textContent: title }), done), ...children);
};
const choice = (type, name, label, checked, onchange) =>
  el("label", { className: "choice" }, el("input", { type, name, checked, onchange }), label);

const views = {
  start() {
    const label = state.settings.used ? tr("Search {0} or enter website name", state.settings.used) : tr("Search the web or enter website name");
    const input = el("input", { id: "home-search", dir: "auto", placeholder: label, ariaLabel: label, autocomplete: "off", spellcheck: false });
    input.onkeydown = e => submitKeys(e, input);
    const form = el("form", {}, input);
    offer(input, form);
    form.onsubmit = e => { e.preventDefault(); if (input.value.trim()) send("go", { text: input.value }); };
    const { look } = state, scene = look.scene in SCENES && !state.private ? look.scene : "", pictured = !!scene || look.picture && !look.scene && !state.private;
    const home = el("section", { className: `home${pictured ? " pictured" : ""}` });
    if (look.clock) home.append(el("div", { className: "clock" }), el("div", { className: "date" }));
    if (state.private) home.append(el("p", { className: "private-note", textContent: tr("This is a private window. It doesn't keep history or cookies once all private windows are closed. Websites, your network and your internet provider can still see your visits, and downloaded files stay on this computer.") }));
    home.append(form, el("div", { id: "sites" }));
    send("home");
    const air = el("div", { className: "air", ariaHidden: "true" });
    if (pictured) {
      const shade = el("div", { className: "shade" });
      shade.style.opacity = look.dim / 100;
      air.append(el("img", { className: "backdrop", alt: "", src: scene ? sceneOf(scene) : ownPicture ?? "data:," }), shade);
      if (!scene && !ownPicture) send("background");
    } else if (look.motes) air.append(el("canvas", { id: "motes" }));
    const customize = button("", () => openPanel("customize"), "customize");
    customize.append(el("span", { className: "icon", ariaHidden: "true", textContent: "\uE70F" }), tr("Customize"));
    return [air, home, customize];
  },
  insecure() {
    const actions = el("div", { className: "actions" }, button(tr("Go back"), () => send("insecure_back"), "primary"),
      button(tr("Continue anyway"), () => { if (performance.now() - viewSince > SETTLE_MS) send("insecure_continue", { url: state.address }); }));
    return el("section", { className: "sheet start" }, el("h1", { textContent: tr("This connection isn't secure") }),
      el("p", { textContent: tr("{0} couldn't be opened over a secure connection. Other people on your network could read or change what you see and type there.", state.host) }), actions);
  },
  shortcuts: () => page(tr("Keyboard shortcuts"), el("p", { className: "lead", textContent: tr("Rest on a line and press the pencil to give it other keys. They belong to this profile.") }), keysList()),
  crashed: () => el("section", { className: "sheet start" }, el("h1", { textContent: tr("This page stopped working") }),
    el("p", { textContent: tr("Reloading usually fixes it. Anything typed into the page may be lost.") }),
    el("div", { className: "actions" }, button(tr("Reload"), () => send("reload"), "primary"))),
  reader() { send("article"); return el("article", { id: "article" }); },
  history: () => library(tr("History"), "history"),
  favorites: () => library(tr("Bookmarks"), "favorites"),
  settings() { return settingsPage(); },
};

// Homepage

function tile({ entry, icon }, removable) {
  const open = button("", () => send("open", { url: entry.url }), "open");
  open.title = entry.url;
  const face = el("div", { className: "face" }, icon ? el("img", { src: icon, alt: "" }) : [...entry.title][0]?.toUpperCase() ?? "?");
  open.append(face, el("span", { dir: "auto", textContent: entry.title || entry.url }));
  const node = el("div", { className: "tile" }, open);
  if (removable) {
    const remove = button("\uE8BB", () => send("remove", { kind: "favorites", entry }), "icon remove");
    remove.ariaLabel = remove.title = tr("Remove {0} from bookmarks", entry.title);
    node.append(remove);
  }
  return node;
}
// The sites added by hand

let editing = null;
function editSite(entry) {
  editing = entry;
  $("site-title").textContent = entry ? tr("Edit site") : tr("Add a site");
  $("site-name").value = entry?.title ?? "";
  $("site-url").value = entry?.url ?? "";
  $("site-why").textContent = "";
  $("site-remove").hidden = !entry;
  $("site").showModal();
  $(entry ? "site-name" : "site-url").select();
}
$("site-cancel").onclick = () => $("site").close();
$("site-remove").onclick = () => { send("site_remove", { url: editing.url }); $("site").close(); };
// It closes when the new list of sites arrives, or stays open and says what is wrong.
$("site").querySelector("form").onsubmit = e => {
  e.preventDefault();
  send("site_put", { old: editing?.url ?? null, name: $("site-name").value, url: $("site-url").value });
};
$("site-url").oninput = $("site-name").oninput = () => { $("site-why").textContent = ""; };
$("site").onpointerdown = e => { if (e.target === $("site")) $("site").close(); };
function siteTile(item) {
  const node = tile(item, false);
  const edit = button("\uE70F", () => editSite(item.entry), "icon remove");
  edit.ariaLabel = edit.title = tr("Edit {0}", item.entry.title);
  node.append(edit);
  return node;
}
function addTile() {
  const open = button("", () => editSite(null), "open");
  open.id = "add-site";
  open.title = tr("Add a site to the homepage");
  open.append(el("div", { className: "face icon", textContent: "\uE710" }), el("span", { textContent: tr("Add") }));
  return el("div", { className: "tile add" }, open);
}
let shownSites = null;
function showHome({ sites: own, room, favorites, frequent }) {
  const sites = $("sites");
  if (!sites) return;
  if ($("site").open) $("site").close();
  const tiles = (items, removable) => el("div", { className: "tiles" }, ...items.map(i => tile(i, removable)));
  const urls = new Set(own.map(s => s.entry.url));
  const mine = el("div", { className: "tiles", id: "own-sites" }, ...own.map(siteTile), ...(room ? [addTile()] : []));
  sites.replaceChildren(mine, ...(!state.look.home_bookmarks ? [] : [el("h2", { textContent: tr("Bookmarks") }),
    favorites.length ? tiles(favorites, true) : el("p", { textContent: tr("Open a site you like and click the star in the address bar to keep it here.") })]),
    ...(frequent.length ? [el("h2", { textContent: tr("Frequently visited") }), tiles(frequent, false)] : []));
  // Only a site that has just been added comes in with a movement.
  if (shownSites) own.forEach((s, i) => { if (!shownSites.has(s.entry.url)) play(mine.children[i], [{ opacity: 0, transform: "scale(.9)" }, { opacity: 1, transform: "none" }], 180); });
  shownSites = urls;
}
function showClock() {
  const clock = document.querySelector(".clock");
  if (!clock) return;
  const now = new Date();
  clock.textContent = now.toLocaleTimeString(LOCALE, { hour: "numeric", minute: "2-digit" });
  document.querySelector(".date").textContent = now.toLocaleDateString(LOCALE, { weekday: "long", month: "long", day: "numeric" });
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

function showArticle({ title, byline, rtl, blocks }) {
  const article = $("article");
  if (!article) return;
  const tags = { heading: "h2", text: "p", item: "li", quote: "blockquote", code: "pre" };
  const letters = blocks.reduce((n, b) => n + b.text.length, 0);
  article.dir = rtl ? "rtl" : "ltr";
  article.replaceChildren(el("h1", { textContent: title }),
    el("div", { className: "byline", textContent: [byline, state.host, tr("{0} min read", Math.max(1, Math.round(letters / 1200)))].filter(Boolean).join(" · ") }),
    ...blocks.map(b => el(tags[b.kind], { textContent: b.text })));
}
addEventListener("keydown", e => { if (e.key === "Escape" && state?.view === "reader" && !e.target.matches("input")) send("close_view"); });

function library(title, kind) {
  const list = el("div", { id: "list" });
  const label = kind === "history" ? tr("Search history") : tr("Search bookmarks");
  const search = el("input", { className: "box", placeholder: label, ariaLabel: label });
  search.oninput = () => send("library", { kind, query: search.value });
  const sheet = page(title, search, list);
  if (kind === "history") sheet.querySelector(".head").insertBefore(button(tr("Clear history"), () => send("clear_history")), sheet.querySelector(".head").lastChild);
  send("library", { kind, query: "" });
  return sheet;
}
function showList({ kind, query, items }) {
  showPanelList(kind, query, items);
  const list = $("list");
  if (!list || state.view !== kind) return;
  list.replaceChildren(...items.map(item => {
    const open = button("", () => send("open", { url: item.url }), "open");
    const when = kind === "history" ? new Date(item.at * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" }) + " · " : "";
    open.append(el("span", { dir: "auto", textContent: item.title || item.url }), el("small", { dir: RTL && when ? "rtl" : "auto", textContent: when + address(item.url) }));
    return el("div", { className: "row" }, open, button(tr("Remove"), () => send("remove", { kind, entry: item })));
  }));
  if (!items.length) list.append(el("p", { textContent: tr("Nothing here.") }));
}

function showView() {
  // Rebuild only when something this view shows has changed, so typing in it is not lost.
  const { look } = state;
  const key = JSON.stringify([state.active, state.view, state.private,
    { start: [state.favorites, state.settings.used, state.settings.frequent, state.colors.mote, look.clock, look.motes, look.home_bookmarks, look.picture, look.scene, look.dim],
      insecure: state.address, extensions: [state.extensions, state.updating], profiles: [state.profiles, state.start] }[state.view]]);
  if (key === shownView) { if (state.view === "downloads") showFiles(); if (state.view === "settings") followSettings(); return; }
  shownView = key;
  const place = `${state.active} ${state.view}`, entering = place !== shownPlace;
  shownPlace = place;
  viewSince = performance.now();
  $("view").replaceChildren(...(views[state.view] ? [views[state.view]()].flat() : []));
  if (state.view === "start") { showClock(); drawMotes(); }
  if (state.view === "downloads") showFiles();
  if (state.view === "settings") drawSection();
  if (entering && byMouse() && $("view").lastElementChild) play($("view").lastElementChild, [{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], 180);
  if (entering && $("motes")) $("motes").className = "settling";
}

// Messages from the program

chrome.webview.addEventListener("message", ({ data }) => {
  if (data.type === "list") return showList(data);
  if (data.type === "home") return showHome(data);
  if (data.type === "site_refused") { $("site-why").textContent = data.why; $("site-url").focus(); return; }
  if (data.type === "bookmarks") { bookmarks = data.items; return state && showBookmarks(); }
  if (data.type === "media") return showMedia(data.items);
  if (data.type === "extension_pictures") { extensionPictures = data.pictures; shownButtons = ""; return state && showButtons(); }
  if (data.type === "background") { ownPicture = data.picture; const shown = document.querySelector(".backdrop"); syncPanel?.(); if (shown && ownPicture && !state?.look.scene) shown.src = ownPicture; return; }
  if (data.type === "suggestions") { if (offered?.typed === data.typed && !offered.at) offered.fills = data.fills; return; }
  if (data.type === "press") return pressButton(data.name);
  if (data.type === "open_menu") return $("menu").click();
  if (data.type === "article") return showArticle(data.article);
  if (data.type === "tab_icon") { tabIcons.set(data.id, data.icon); if (state) showTabs(); return; }
  if (data.type === "refused") return showRefused(data.kept ? tr("Saved for later") : data.kept === false ? tr("This link can't be saved") : tr("Nothing else opens in focus mode"));
  if (data.type === "rules") { showNotices(data); return showRules(data); }
  if (data.type === "keys") return setKeys(data);
  if (data.type === "key_refused") return keyRefused(data);
  if (data.type === "passwords") return showLogins(data);
  if (data.type === "secret") return showSecret(data);
  if (data.type === "settings_at") return openSection(data.section, true);
  if (data.type === "incoming") return showIncoming(data);
  if (data.type === "place_tab") return placeTab(data.id, data.x / devicePixelRatio);
  if (data.type === "focus") { if (data.id === "profile-name") newPerson(); const box = $(data.id); box.focus(); box.select(); return; }
  state = data;
  paint({ ...state.look.style, ...state });
  document.documentElement.dataset.density = state.look.density;
  document.documentElement.classList.toggle("address-left", state.look.address_left);
  document.documentElement.classList.toggle("full-address", state.look.full_address);
  $("chrome").hidden = state.fullscreen;
  $("reader").hidden = !state.readable;
  $("reader").classList.toggle("on", state.view === "reader");
  $("reader").title = keyed(state.view === "reader" ? tr("Leave reader view (F9)") : tr("Reader view (F9)"));
  $("star").hidden = !state.can_favorite;
  $("star").classList.toggle("on", state.favorite);
  $("star").textContent = state.favorite ? "\uE735" : "\uE734";
  $("star").ariaLabel = state.favorite ? tr("Remove bookmark") : tr("Add bookmark");
  $("star").title = keyed(`${$("star").ariaLabel} (Ctrl+D)`);
  $("private").hidden = !state.private;
  $("new-tab").hidden = !!state.focus;
  if (!state.focus) showRefused("");
  showFocus();
  $("back").disabled = !state.can_back;
  $("forward").disabled = !state.can_forward;
  $("reload").disabled = state.view !== "web" && state.view !== "crashed";
  $("reload").textContent = state.loading ? "\uE711" : "\uE72C";
  $("reload").ariaLabel = $("reload").title = state.loading ? tr("Stop") : tr("Reload");
  $("maximize").textContent = state.maximized ? "\uE923" : "\uE922";
  $("maximize").ariaLabel = state.maximized ? tr("Restore") : tr("Maximize");
  showPeople();
  showButtons();
  showBookmarks();
  showPanel();
  showTools();
  showStore();
  showAddress();
  showTabs();
  showBars();
  showView();
});
const sendHeight = () => send("chrome_height", { height: Math.round($("chrome").getBoundingClientRect().height * devicePixelRatio), panel: Math.round($("panel").getBoundingClientRect().width * devicePixelRatio) });
const sizes = new ResizeObserver(sendHeight);
sizes.observe($("chrome"));
sizes.observe($("panel"));
addEventListener("resize", () => fitButtons());
addEventListener("resize", sendHeight); // also when moving to a screen with different scaling
addEventListener("contextmenu", e => { if (!e.target.matches("input")) e.preventDefault(); if (e.target.closest("#toolbar") && !e.target.matches("input")) send("toolbar_menu", { name: e.target.closest("[data-button]")?.dataset.button ?? null, ...at(e) }); });
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => { if (!e.target.matches("input")) e.preventDefault(); });
