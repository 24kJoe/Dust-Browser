"use strict";
// Titles and addresses come from websites: they are only ever inserted as text.
const $ = id => document.getElementById(id);
const send = (cmd, data = {}) => chrome.webview.postMessage({ cmd, ...data });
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
$("pause-focus").onclick = () => send("focus_pause");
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
  document.documentElement.classList.toggle("plain", !!focus?.plain);
  if (focus) { const b = $("pause-focus"); b.hidden = focus.over; b.textContent = focus.paused ? "\uE768" : "\uE769"; b.title = b.ariaLabel = focus.paused ? tr("Resume") : tr("Pause"); $("focus-chip").classList.toggle("resting", focus.resting); }
  $("stray").hidden = !focus?.strayed;
  $("over").hidden = !focus?.over;
  if (!focus) return;
  if (focus.strayed) $("stray-text").textContent = tr("{0} is outside this focus session.", focus.strayed);
  const waits = focus.later ? " " + (focus.later === 1 ? tr("The link you saved opens when you finish.") : tr("The {0} links you saved open when you finish.", focus.later)) : "";
  if (focus.over) $("over-text").textContent = (focus.goal ? tr("Time is up for \"{0}\". A short break helps before you go on.", focus.goal) : tr("Time is up. A short break helps before you go on.")) + waits;
  if ($("focus-chip").classList.contains("refused")) return;
  const left = focus.ends && !focus.over ? focus.ends - Date.now() : 0;
  $("focus-text").textContent = [focus.resting ? tr("Break") : focus.goal || tr("Focus"), focus.rounds > 1 && !focus.over ? `${focus.round}/${focus.rounds}` : "", focus.over ? tr("time is up") : focus.paused ? tr("paused") : focus.ends ? timeLeft(focus.ends) : "", focus.later ? tr("{0} for later", focus.later) : ""].filter(Boolean).join(" · ");
  // Wakes only when the text changes: once a minute, and every second in the last one.
  if (left > 0) focusTimer = setTimeout(showFocus, left > 61000 ? (left - 60000) % 60000 + 50 : 1000);
}

/** What stands for Dust's own pages in the row of tabs. */
const ownIcons = { start: "\uE80F", settings: "\uE713", downloads: "\uE896", favorites: "\uE734", extensions: "\uEA86", profiles: "\uE77B", passwords: "\uE8D7", time: "\uE823", enough: "\uE823", history: "\uE81C", shortcuts: "\uE765", failed: "\uE7BA", crashed: "\uE7BA", insecure: "\uE7BA" };
/** One line at the top: a new version, or Dust as the browser for links. It never comes twice in a row, and "never" means never. */
let suggested = "";
function showSuggestion() {
  const { update } = state, { ask, there, done, bring, about } = update, key = JSON.stringify([ask, there, done, bring, about]);
  $("suggest").hidden = !ask;
  if (!ask || key === suggested) return;
  suggested = key;
  $("suggest-stars").hidden = ask !== "rate";
  const say = (icon, text, yes, onYes, later, onLater, never, onNever) => {
    $("suggest-icon").textContent = icon; $("suggest-text").textContent = text;
    for (const [id, label, does] of [["suggest-yes", yes, onYes], ["suggest-later", later, onLater], ["suggest-never", never, onNever]]) { $(id).hidden = !label; $(id).textContent = label ?? ""; $(id).onclick = does; }
  };
  const close = () => send("update", { do: "close" }), more = () => { openSection("updates"); send("shortcut", { name: "settings" }); };
  const account = (what, extra = {}) => () => send("account", { ask: { do: what, ...extra } });
  if (ask === "account") {
    // Another reason each time, so that it tells something new.
    const reasons = [tr("A free account keeps your theme and settings, also when you change computers."), tr("Installing Dust again? With a free account your settings and bookmarks come back."), tr("Your bookmarks and homepage can wait for you on another computer. The account is free.")];
    if (state.settings.assistant.on) reasons.push(tr("A free account gives the assistant up to 40 questions a day, and keeps your settings too."));
    say("\uE77B", reasons[(about.times - 1) % reasons.length], tr("Make an account"), account("connect"), tr("Not now"), account("later"), tr("Don't ask again"), account("never"));
  } else if (ask === "copy") {
    say("\uE777", tr("Your account has your settings from {0}. Bring them here?", new Date(about.at * 1000).toLocaleDateString(LOCALE, { dateStyle: "medium" })), tr("Bring them here"), account("bring", { yes: true }), tr("Keep these"), account("bring", { yes: false }));
  } else if (ask === "rate") {
    $("suggest-stars").replaceChildren(...rateStars(() => 0, n => { rating.stars = n; account("later")(); openFeedback(); }));
    say("\uE734", tr("How do you like Dust?"), null, null, tr("Not now"), account("later"), tr("Don't ask again"), account("never"));
  } else if (ask === "default") {
    const wait = days => () => send("choose", { choice: { default_after: days ? Math.round(Date.now() / 1000) + days * 86400 : Number.MAX_SAFE_INTEGER } });
    say("\uE774", tr("Open links from other programs in Dust? Choose it as your default browser in Windows."), tr("Choose Dust"), () => send("update", { do: "make_default" }), tr("Not now"), wait(14), tr("Don't ask again"), wait(0));
  } else if (ask === "done") {
    const good = done.ok && !done.back;
    if (good && bring) return say("\uE73E", tr("Dust is now version {0}. Bring your things over from your other browser?", done.version), tr("Bring in"), () => { close(); openBringing(); }, tr("What's new"), () => { close(); more(); }, tr("Not now"), close);
    say(good ? "\uE73E" : "\uE777", good ? tr("Dust is now version {0}.", done.version) : done.back ? tr("You are back on version {0}.", state.settings.version) : tr("The update to {0} didn't work here, so your earlier version is back. Nothing was lost.", done.version), good ? tr("What's new") : null, () => { close(); more(); }, tr("Done"), close);
  } else if (there.ready) say("\uE777", tr("Dust {0} is ready. It goes in when you close Dust, or now.", there.version), tr("Restart now"), () => send("update", { do: "install" }), tr("What's new"), more, tr("Later"), close);
  else say("\uE777", tr("Dust {0} is out.", there.version), tr("See it"), more, tr("Later"), close);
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
$("address").onfocus = () => { $("address").value = state.address || ownAddress(); $("address").select(); };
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

/** Dust's own pages have addresses too, which can be typed. */
const ownPages = { settings: () => ["settings", settingsAt], history: () => ["history"], favorites: () => ["bookmarks"], downloads: () => ["downloads"], extensions: () => ["extensions"], profiles: () => ["profiles"], passwords: () => ["passwords", vaultAt], time: () => ["time", timeAt], shortcuts: () => ["shortcuts"] };
const ownAddress = () => ownPages[state.view] ? `dust://${ownPages[state.view]().join("/")}` : "";
const logo = () => el("img", { className: "logo", src: LOGO, alt: "", draggable: false });

/** Until it is clicked, the address stands there without what every one begins with, and the name of the site is the clearest part. */
function coverAddress(address) {
  const cover = $("address-shown"), [, host, rest] = /^https?:\/\/(?:[^/?#@]*@)?(?:www\.(?=[^/?#]*\.))?([^/?#]+)(.*)$/s.exec(address || "") ?? [];
  cover.hidden = !host;
  if (!host || cover.dataset.of === address) return;
  cover.dataset.of = address;
  // Letters of other languages are readable, and what cannot be seen or turns the direction stays written out.
  let plain = rest === "/" ? "" : rest;
  try { plain = decodeURI(plain).replace(/[\s\p{C}\u115f\u1160\u3164\uffa0\u2800]/gu, encodeURIComponent); } catch { /* Written in another way than usual. */ }
  cover.replaceChildren(el("bdi", { className: "host", textContent: host }), el("bdi", { dir: "ltr", textContent: plain.slice(0, 600) }));
}

function showAddress() {
  const own = ownAddress();
  if (!(document.hasFocus() && document.activeElement === $("address"))) {
    const full = state.look.full_address && !own && state.address;
    $("address").value = full || (state.search ? `${state.search.words} \u2013 ${state.search.engine}` : own || state.host);
    coverAddress(full);
    $("address").scrollLeft = 0; // the site first, whatever was read of it before
  }
  $("address").title = own || state.address;
  const security = $("security");
  const [icon, label] = {
    secure: ["\uE72E", tr("Secure connection")], insecure: [tr("Not secure"), tr("Not secure")],
    local: ["\uE7F8", tr("On this computer")], none: ["\uE721", tr("Search")],
  }[state.security];
  security.textContent = icon;
  security.ariaLabel = security.title = label;
  security.className = state.security === "insecure" ? "insecure" : `icon ${state.security}`;
  security.disabled = state.view !== "web" || state.security === "none";
  if (own) {
    security.replaceChildren(logo(), el("span", { textContent: "Dust" }));
    security.className = "own";
    security.ariaLabel = security.title = tr("A page of Dust's own");
  }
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
  chip.onpointerdown = e => {
    if (e.button !== 0) return;
    groupDrag = { group: tabNodes.get(id).group, chip, pointer: e.pointerId, x: e.clientX, y: e.clientY, live: false };
    chip.setPointerCapture(e.pointerId);
  };
  const node = el("div", { tabIndex: 0 }, chip, icon, name, sound, close);
  node.role = "tab";
  node.onpointerdown = e => {
    if (e.button !== 0 || e.target === close || e.target === sound || e.target === chip) return;
    drag = { id, node, startX: e.clientX, startY: e.clientY, x: spotOf(e), grab: spotOf(e) - edgeOf(node), live: false };
    node.setPointerCapture(e.pointerId); // keeps the drag going outside the window
    if (id !== state.active) send("select_tab", { id });
  };
  node.onauxclick = e => { if (e.button === 1) send("close_tab", { id }); };
  node.onmousedown = e => { if (e.button === 1) e.preventDefault(); };
  node.oncontextmenu = e => send("tab_menu", { id, ...at(e) });
  node.onkeydown = e => { if (e.key === "Enter" && e.target === node) send("select_tab", { id }); };
  return { node, icon, name, sound, close, chip, group: null, shownIcon: null };
}
/** Whether the tabs stand at the side, one below the other. Places in the row are then counted from the top. */
let sideways = false;
const spotOf = e => sideways ? e.clientY : along(e.clientX);
const edgeOf = node => sideways ? node.getBoundingClientRect().top : startOf(node);
const lengthOf = node => sideways ? node.offsetHeight : node.offsetWidth;
const shift = by => sideways ? `translateY(${by}px)` : `translateX(${by * WAY}px)`;
function turnTabs() {
  const side = !!state.look.side_tabs;
  const root = document.documentElement.classList, narrow = side && !!state.look.tabs_narrow;
  $("side").hidden = !side || state.fullscreen;
  // Left and right are those of the screen, in every language.
  root.toggle("side-end", side && !!state.look.tabs_right !== RTL);
  if (root.contains("side-narrow") !== narrow) { root.toggle("side-narrow", narrow); growTabs(narrow && $("side").matches(":hover"), 0); }
  $("side-fold").textContent = narrow ? "\uE718" : !!state.look.tabs_right ? "\uE76C" : "\uE76B";
  $("side-fold").title = $("side-fold").ariaLabel = narrow ? tr("Keep the tabs open") : tr("Only show icons");
  if (side === sideways) return;
  sideways = side;
  drag = null;
  document.documentElement.classList.toggle("side-tabs", side);
  $(side ? "side" : "tab-list")[side ? "prepend" : "after"]($("tabs"), $("new-tab"));
  shownActive = shownOrder = null;
}
/** Tabs of which only the pictures show open under the pointer, and close a moment after it left. */
let growTimer = 0;
function growTabs(open, wait) {
  clearTimeout(growTimer);
  growTimer = setTimeout(() => {
    if (!open && (drag || groupDrag)) return growTabs(false, 200);
    document.documentElement.classList.toggle("side-wide", open && !!state.look.tabs_narrow);
  }, wait);
}
$("side").onpointerenter = () => growTabs(true, 140);
$("side").onpointerleave = () => growTabs(false, 220);
$("side-fold").onclick = () => { setLook(l => { l.tabs_narrow = !l.tabs_narrow; }); turnTabs(); };
$("tab-list").onclick = () => send("tab_list", startOfNode($("tab-list")));
const groupOf = tab => tab.group == null ? undefined : state.groups.find(g => g.id === tab.group);
const orderOf = tabs => tabs.map(t => { const group = groupOf(t); return `${t.id}${t.pinned ? "p" : ""}${t.group ?? ""}${group?.folded ? "f" : ""}${group?.away ? "a" : ""}`; }).join();
/** The tabs that are in the row. The ones of groups that were put away come after them. */
const inRow = () => state.tabs.filter(t => !groupOf(t)?.away);
/** Where every tab is in the row, counted from where the row starts. */
const boxesOf = () => state.tabs.map(t => { const { offsetLeft, offsetTop, offsetHeight, offsetWidth: width } = tabNodes.get(t.id).node; return sideways ? { left: offsetTop, width: offsetHeight } : { left: RTL ? $("tabs").clientWidth - offsetLeft - width : offsetLeft, width }; });
const scrolled = () => sideways ? $("tabs").scrollTop : Math.abs($("tabs").scrollLeft);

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
    const row = edgeOf(bar) - scrolled();
    const widths = new Map();
    for (const [id, { node }] of tabNodes) { before.set(id, edgeOf(node)); widths.set(id, lengthOf(node)); }
    bar.classList.remove("sorting");
    for (const t of tabNodes.values()) { if (t.node.style.transform) t.node.style.transform = ""; t.slide?.cancel(); t.slide = null; }
    const here = new Set(state.tabs.map(t => t.id));
    for (const id of [...tabNodes.keys()]) if (!here.has(id)) {
      removeTab(id, { [sideways ? "top" : "left"]: `${before.get(id) - row}px`, [sideways ? "height" : "width"]: `${widths.get(id)}px` });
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
    const icon = (tab.web && tabIcons.get(tab.id)) || (ownIcons[tab.view] ?? "\uE774");
    // With hundreds of tabs nearly all of them are as they were. A drag changes them by itself, so then every one is written again.
    const shown = drag ? null : JSON.stringify([tab.title, tab.loading, tab.pinned, tab.asleep, tab.split, tab.playing, tab.muted, tab.id === state.active, first, group?.name, group?.color, group?.folded, group?.away, icon === t.shownIcon]);
    if (shown && shown === t.shown) continue;
    t.shown = shown;
    t.chip.hidden = !first || group.away;
    if (first) {
      t.chip.textContent = group.name;
      t.chip.title = t.chip.ariaLabel = tr(group.folded ? "{0}: show its tabs" : "{0}: fold its tabs", group.name || tr("Group"));
      t.chip.ariaExpanded = String(!group.folded);
    }
    if (group) t.node.dataset.color = group.color; else delete t.node.dataset.color;
    t.node.className = `tab${group ? " grouped" : ""}${group?.folded ? first && !group.away ? " name-only" : " folded" : ""}${tab.loading ? " loading" : ""}${tab.pinned ? " pinned" : ""}${tab.asleep ? " asleep" : ""}${tab.split ? " split" : ""}${drag?.live && drag.id === tab.id ? " dragging" : ""}`;
    t.node.ariaLabel = tab.title;
    t.node.title = tab.asleep ? `${tab.title}\n${tr("Sleeping to save memory")}` : tab.title;
    t.node.ariaSelected = String(tab.id === state.active);
    t.name.textContent = tab.title;
    t.close.ariaLabel = tr("Close {0}", tab.title);
    t.sound.hidden = !tab.playing && !tab.muted;
    t.sound.textContent = tab.muted ? "\uE74F" : "\uE767";
    t.sound.ariaLabel = t.sound.title = tab.muted ? tr("Unmute") : tr("Mute");
    if (icon !== t.shownIcon) {
      t.shownIcon = icon;
      t.icon.classList.toggle("icon", !icon.startsWith("data:"));
      t.icon.replaceChildren(icon.startsWith("data:") ? el("img", { src: icon, alt: "" }) : icon);
    }
  }
  const active = tabNodes.get(state.active)?.node;
  if (shownActive !== state.active && !drag?.live) { shownActive = state.active; glide = null; active?.scrollIntoView({ inline: "nearest", block: "nearest" }); }
  if (moved && shownOrder !== null) {
    for (const id of added) play(tabNodes.get(id).node, [{ opacity: 0, transform: `translateX(${-14 * WAY}px) scale(.95)` }, { opacity: 1, transform: "none" }], 180);
    // Slide every other tab from where it was to its new place. All are measured first, then all are moved.
    const slides = [...before].map(([id, left]) => [tabNodes.get(id), left - edgeOf(tabNodes.get(id).node)]);
    // Only what somebody can see moves, before or after.
    const from = edgeOf(bar) - 60, to = from + lengthOf(bar) + 120;
    const seen = ([t, by]) => { const now = edgeOf(t.node), wide = lengthOf(t.node); return Math.min(now, now + by) < to && Math.max(now, now + by) + wide > from; };
    for (const [t, by] of slides.filter(s => Math.abs(s[1]) > 0.5 && seen(s))) t.slide = play(t.node, [{ transform: shift(by) }, { transform: "none" }], 180);
  }
  shownOrder = order;
}
/** The row glides to where the wheel sends it: at once in the right direction, and slower towards the end. Another turn only moves the goal. */
let glide = null;
$("tabs").onwheel = e => {
  if (sideways || e.ctrlKey) return;
  e.preventDefault();
  const bar = $("tabs"), by = e.deltaY * WAY || e.deltaX, most = bar.scrollWidth - bar.clientWidth;
  const goal = Math.max(RTL ? -most : 0, Math.min(RTL ? 0 : most, (glide?.goal ?? bar.scrollLeft) + by));
  if (calm.matches || !state.settings.smooth || document.documentElement.classList.contains("bare-work")) { bar.scrollLeft = goal; return; }
  if (glide) { glide.goal = goal; return; }
  glide = { goal, at: bar.scrollLeft, last: performance.now() };
  requestAnimationFrame(function step(now) {
    if (!glide) return;
    glide.at += (glide.goal - glide.at) * (1 - Math.exp(-Math.max(4, now - glide.last) / 55));
    glide.last = now;
    if (Math.abs(glide.goal - glide.at) < 0.5) { bar.scrollLeft = glide.goal; glide = null; return; }
    bar.scrollLeft = glide.at;
    requestAnimationFrame(step);
  });
};

// Dragging a tab: it follows the mouse along the row, and leaves the window when pulled away from it.

const GAP = 4; // between two tabs, as in the style sheet
function startDrag() {
  glide = null;
  const bar = $("tabs");
  const from = state.tabs.findIndex(t => t.id === drag.id);
  const boxes = boxesOf();
  // Pinned tabs stay among the pinned ones, and the others after them.
  const pinned = state.tabs.filter(t => t.pinned).length;
  const [first, last] = state.tabs[from].pinned ? [0, pinned - 1] : [pinned, inRow().length - 1];
  Object.assign(drag, { live: true, from, to: from, boxes, first, last });
  for (const t of tabNodes.values()) { t.slide?.cancel(); t.shown = null; } // a tab can be caught while it still slides
  bar.classList.add("sorting");
  drag.node.classList.add("dragging");
  requestAnimationFrame(scrollAtEdges);
}
function moveDrag() {
  const { boxes, from, first, last } = drag;
  const box = boxes[from], end = boxes[last].left + boxes[last].width - box.width;
  const left = Math.max(boxes[first].left, Math.min(end, drag.x - drag.grab - edgeOf($("tabs")) + scrolled()));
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
  const lean = drag.x - drag.grab - edgeOf($("tabs")) + scrolled() - place;
  drag.group = state.tabs[from].pinned ? null : before === after ? before : lean < -12 ? before : lean > 12 ? after : own === before || own === after ? own : null;
  const color = state.groups.find(g => g.id === drag.group)?.color;
  drag.node.classList.toggle("grouped", !!color);
  if (color) drag.node.dataset.color = color; else delete drag.node.dataset.color;
  state.tabs.forEach((t, i) => {
    const by = i === from ? left - box.left : i > from && i <= to ? -box.width - GAP : i < from && i >= to ? box.width + GAP : 0;
    tabNodes.get(t.id).node.style.transform = by ? shift(by) : "";
  });
}
function scrollAtEdges() {
  if (!drag?.live) return;
  const bar = $("tabs"), left = edgeOf(bar), right = left + lengthOf(bar), was = scrolled(), by = drag.x < left + 30 ? -8 : drag.x > right - 30 ? 8 : 0;
  if (by) bar.scrollBy(sideways ? { top: by } : { left: by * WAY });
  if (scrolled() !== was) moveDrag();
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
  drag.x = spotOf(e);
  const row = $(sideways ? "side" : "strip").getBoundingClientRect();
  const alone = inRow().length === 1;
  if (!drag.live && Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) < 5) return;
  // Groups in the bookmarks bar take a tab too, so on its way there it stays in the window.
  const groups = !alone && !$("bookmarks").hidden && $("kept").children.length ? $("bookmarks").getBoundingClientRect() : null;
  const onto = groups && e.clientY >= groups.top ? document.elementsFromPoint(e.clientX, e.clientY).map(n => n.closest("#kept button")).find(Boolean) : null;
  if (onto !== drag.onto) { drag.onto?.classList.remove("aimed"); onto?.classList.add("aimed"); drag.onto = onto; }
  const off = sideways ? e.clientY < -30 || e.clientY > row.bottom + 30 || e.clientY >= row.top && (e.clientX < row.left - 30 || e.clientX > row.right + 30) : e.clientY < row.top - 30 || e.clientY > (groups ? groups.bottom + 8 : row.bottom + 30);
  if (alone || off || e.clientX < -30 || e.clientX > innerWidth + 30) {
    const { id, grab, startX, startY } = drag;
    drag.onto = null;
    if (drag.live) { drag.to = drag.from; drag.group = undefined; endDrag(); }
    drag = null;
    // Where the mouse will hold the new window: on its first tab.
    send("tear_tab", { id, x: Math.round((sideways ? startX : along(8 + grab)) * devicePixelRatio), y: Math.round((sideways ? row.top + grab : startY) * devicePixelRatio) });
    return;
  }
  if (!drag.live) startDrag();
  moveDrag();
});
addEventListener("pointerup", endDrag);
for (const name of ["pointercancel", "blur"]) addEventListener(name, () => { drag?.onto?.classList.remove("aimed"); if (drag) drag.onto = null; endDrag(); });

// A group is dragged by its name: along the row to another place, or out of the window to get one of its own.
let groupDrag = null;
const membersOf = group => state.tabs.filter(t => t.group === group).map(t => tabNodes.get(t.id)?.node).filter(Boolean);
/** Before which of the other tabs the group would go, and where on the screen that is. */
function groupSpot(e, group = groupDrag.group) {
  const spot = spotOf(e), others = inRow().filter(t => t.group !== group), pinned = others.filter(t => t.pinned).length;
  let to = Math.max(pinned, others.filter(t => { const { node } = tabNodes.get(t.id); return edgeOf(node) + lengthOf(node) / 2 < spot; }).length);
  while (to > 0 && to < others.length && others[to].group != null && others[to].group === others[to - 1].group) to++;
  const near = others[to] ?? others.at(-1), { node } = tabNodes.get(near.id);
  return { to, line: edgeOf(node) + (others[to] ? -GAP / 2 : lengthOf(node) + GAP / 2) };
}
function endGroupDrag() {
  const g = groupDrag;
  groupDrag = null;
  if (!g?.live) return;
  g.ghost.remove();
  g.mark.remove();
  membersOf(g.group).forEach(n => n.classList.remove("carried"));
  // Letting go is not a click that folds it.
  addEventListener("click", e => { e.stopPropagation(); e.preventDefault(); }, { capture: true, once: true, signal: AbortSignal.timeout(50) });
}
addEventListener("pointermove", e => {
  const g = groupDrag;
  if (!g || e.pointerId !== g.pointer) return;
  if (!(e.buttons & 1)) return endGroupDrag();
  if (!g.live && Math.hypot(e.clientX - g.x, e.clientY - g.y) < 6) return;
  const row = $(sideways ? "side" : "strip").getBoundingClientRect();
  const alone = inRow().every(t => t.group === g.group);
  const out = e.clientX < -20 || e.clientX > innerWidth + 20 || e.clientY < row.top - 30 || e.clientY > row.bottom + 30 || sideways && (e.clientX < row.left - 30 || e.clientX > row.right + 30);
  if (alone || out) {
    const { group, x, y } = g;
    endGroupDrag();
    return send("tear_group", { group, ...at({ clientX: Math.min(x, 160), clientY: Math.min(y, 24) }) });
  }
  if (!g.live) {
    g.live = true;
    g.ghost = el("div", { id: "group-ghost", ariaHidden: "true" }, el("b", { dir: "auto", textContent: g.chip.textContent || tr("Group") }), el("span", { textContent: membersOf(g.group).length }));
    g.ghost.dataset.color = state.groups.find(x => x.id === g.group)?.color;
    g.mark = el("div", { id: "group-mark", ariaHidden: "true" });
    document.body.append(g.ghost, g.mark);
    membersOf(g.group).forEach(n => n.classList.add("carried"));
  }
  const { to, line } = groupSpot(e), bar = $("tabs").getBoundingClientRect();
  g.to = to;
  g.ghost.style.translate = `${e.clientX - 20}px ${e.clientY - 14}px`;
  g.mark.className = sideways ? "flat" : "";
  g.mark.style.translate = sideways ? `${bar.left}px ${line - 1}px` : `${(RTL ? innerWidth - line : line) - 1}px ${bar.top + 8}px`;
});
addEventListener("pointerup", () => { const g = groupDrag; if (g?.live && g.to !== undefined) send("move_group", { group: g.group, to: g.to }); endGroupDrag(); });
for (const name of ["pointercancel", "blur"]) addEventListener(name, endGroupDrag);

/** Shows where a tab from another window would go while it is held over this row. */
function showIncoming({ x, y, title, icon, web, group }) {
  const bar = $("tabs");
  let ghost = $("incoming");
  if (x === null) {
    ghost?.remove();
    bar.classList.remove("sorting");
    bar.style.paddingInlineEnd = bar.style.paddingBlockEnd = ""; // `padding` alone leaves these two as they are
    for (const t of tabNodes.values()) t.node.style.transform = "";
    return;
  }
  if (!ghost) {
    const image = icon ? el("img", { src: icon, alt: "" }) : web ? "\uE774" : "\uE80F";
    ghost = el("div", { id: "incoming", className: "tab", ariaHidden: "true" }, ...(group ? [el("b", { className: "held-group", dir: "auto", textContent: group.name || tr("Group") }), el("span", { className: "name", textContent: group.count })]
      : [el("span", { className: icon ? "site" : "site icon" }, image), el("span", { className: "name", dir: "auto", textContent: title })]));
    if (group) ghost.dataset.color = group.color;
    bar.append(ghost);
    bar.classList.add("sorting");
  }
  const boxes = boxesOf().slice(0, inRow().length);
  const width = Math.min(200, boxes.at(-1).width), at = spotOf({ clientX: x / devicePixelRatio, clientY: y / devicePixelRatio }) - edgeOf(bar) + scrolled();
  const pinned = state.tabs.filter(t => t.pinned).length;
  let to = Math.max(pinned, boxes.filter(b => b.left + b.width / 2 < at).length);
  // A group never goes into the middle of another one.
  const row = inRow();
  while (group && to > 0 && to < row.length && row[to].group != null && row[to].group === row[to - 1].group) to++;
  bar.style[sideways ? "paddingBlockEnd" : "paddingInlineEnd"] = `${width + 2}px`;
  ghost.style[sideways ? "height" : "width"] = `${width}px`;
  ghost.style[sideways ? "top" : "insetInlineStart"] = `${to < boxes.length ? boxes[to].left : boxes.at(-1).left + boxes.at(-1).width + 2}px`;
  state.tabs.forEach((t, i) => { tabNodes.get(t.id).node.style.transform = i < to ? "" : shift(width + GAP); });
}

/** A tab dropped here from another window goes where the mouse was. */
function placeTab(id, x, y) {
  const others = inRow().filter(t => t.id !== id), spot = spotOf({ clientX: x, clientY: y });
  const ends = t => { const { node } = tabNodes.get(t.id), from = edgeOf(node); return [from, from + lengthOf(node)]; };
  const to = others.filter(t => { const [from, until] = ends(t); return (from + until) / 2 < spot; }).length;
  const over = others.find(t => { const [from, until] = ends(t); return spot >= from && spot < until; });
  send("move_tab", { id, to, ...(over?.group != null ? { group: over.group } : {}) });
}

/** The same for a whole group. */
function placeGroup(group, x, y) {
  if (inRow().some(t => t.group !== group)) send("move_group", { group, to: groupSpot({ clientX: x, clientY: y }, group).to });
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
  showDialog();
  $("prompt").hidden = !state.prompt || state.prompt.value !== undefined;
  if (!$("prompt").hidden) {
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
  const badge = el("span", { className: "badge icon", ariaHidden: "true", textContent: ownIcons[state.view] ?? "" });
  return el("section", { className: "sheet" }, el("div", { className: "head" }, badge, el("h1", { textContent: title })), ...children);
};
/** A page of Dust's own that fills the window: its parts at the side, a search above, and the rest in the middle. */
const wholePage = (kind, title, nav, body, find) => {
  for (const b of nav.querySelectorAll("button")) b.title = b.textContent.slice(1);
  return el("section", { className: `settings ${kind}` }, el("div", { className: "shell" }, el("div", { className: "brand" }, logo(), el("span", { textContent: title })), ...(find ? [el("div", { className: "find" }, find)] : []), nav, el("div", { className: "middle" }, body)));
};
const toTop = () => { const middle = document.querySelector(".middle"); if (middle) middle.scrollTop = 0; document.querySelector(".settings nav [aria-current=page]")?.scrollIntoView({ block: "nearest", inline: "center" }); if (state) showAddress(); };
const choice = (type, name, label, checked, onchange) =>
  el("label", { className: "choice" }, el("input", { type, name, checked, onchange }), label);

const views = {
  start() {
    if (state.welcome) return welcome();
    const label = state.settings.used ? tr("Search {0} or enter website name", state.settings.used) : tr("Search the web or enter website name");
    const input = el("input", { id: "home-search", dir: "auto", placeholder: label, ariaLabel: label, autocomplete: "off", spellcheck: false });
    input.onkeydown = e => submitKeys(e, input);
    const form = el("form", {}, input);
    offer(input, form);
    form.onsubmit = e => { e.preventDefault(); if (input.value.trim()) send("go", { text: input.value }); };
    const { look } = state, scene = look.scene in SCENES && !state.private ? look.scene : "", pictured = !!scene || look.picture && !look.scene && !state.private;
    const home = el("section", { className: `home${pictured ? " pictured" : ""}` });
    const greeting = [el("div", { className: "hello", textContent: hello() })];
    // The hours stand on the minutes, and the rest beside them.
    if (state.private) home.append(...privateHome(form));
    else if (look.clock) home.append(el("div", { className: "now" }, el("div", { className: "clock", role: "img" }, el("span"), el("span")), el("div", { className: "beside" }, ...greeting, el("div", { className: "date" }), form)));
    else home.append(...greeting, form);
    home.append(el("div", { id: "sites" }));
    send("home");
    const moves = look.moving && !state.light, air = el("div", { className: `air${pictured ? "" : " plain"}${moves ? " moves" : ""}`, ariaHidden: "true" });
    if (pictured) {
      const shade = el("div", { className: "shade" });
      shade.style.opacity = look.dim / 100;
      air.append(el("img", { className: "backdrop", alt: "", src: scene ? sceneOf(scene) : ownPicture ?? "data:," }), shade);
      if (!scene && !ownPicture) send("background");
    } else if (look.motes && !state.bare) air.append(...[0, 1, 2].slice(0, moves ? 3 : 1).map(n => { const c = el("canvas", { className: "motes" }); c.dataset.depth = moves ? n : "all"; return c; }));
    const customize = button("", () => openPanel("customize"), "customize");
    customize.append(el("span", { className: "icon", ariaHidden: "true", textContent: "\uE70F" }), tr("Customize"));
    const today = button("", () => { timeAt = "overview"; send("show_view", { name: "time" }); }, "today");
    today.id = "today";
    today.hidden = true;
    if (state.private) return [air, home];
    return [air, home, el("div", { id: "home-shortcuts", className: "home-shortcuts", hidden: true }), today, customize];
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

// The beginning

let welcomeAt = 0;
/** Three short questions for somebody new. Each can be left out, and all of it can be changed later. */
function welcome() {
  const done = () => { welcomeAt = 0; send("account", { ask: { do: "welcomed" } }); };
  const card = el("section", { className: "welcome", ariaLabel: tr("Welcome to Dust") });
  const draw = move => {
    const title = text => el("h1", { textContent: text }), says = text => el("p", { textContent: text }), last = welcomeAt === 2;
    const next = button(tr("Next"), () => { welcomeAt++; draw(true); }, "primary");
    let parts;
    if (welcomeAt === 0) {
      const theme = segmented(tr("Theme"), [["System", tr("Windows")], ["Light", tr("Light")], ["Dark", tr("Dark")]], v => { send("set_theme", { theme: v }); theme.mark(v); }).mark(state.settings.theme);
      const colors = el("div", { className: "welcome-colors", role: "group", ariaLabel: tr("Color") }, ...state.settings.swatches.map(([name, color]) => {
        const b = button("", () => { setLook(l => { l.style.color = color || null; }); for (const n of colors.children) n.ariaPressed = String(n === b); }, "swatch");
        b.title = b.ariaLabel = tr(name); b.style.setProperty("--one", color || "#1d6478"); b.style.setProperty("--two", color ? `color-mix(in srgb, ${color} 25%, white)` : "#e7e4e0"); b.ariaPressed = String((state.look.style.color ?? "") === color);
        return b;
      }), el("input", { type: "color", title: tr("Any color"), ariaLabel: tr("Any color"), value: state.look.style.color ?? state.colors.accent, oninput: e => { setLook(l => { l.style.color = e.target.value; }); for (const n of colors.children) n.ariaPressed = "false"; } }));
      parts = [title(tr("Welcome to Dust")), says(tr("Choose how it looks. You can change everything later.")), theme, colors, next];
    } else if (welcomeAt === 1) {
      const none = button(tr("No, thanks"), () => { assist("on", { on: false }); mark("None"); }), who = helpers(mark), mine = who.querySelectorAll("button");
      function mark(name) { for (const b of [...mine, none]) b.ariaPressed = String(b === none ? name === "None" : b.dataset.helper === name); }
      who.append(none);
      mark(chosenHelper() || "None");
      parts = [title(tr("Do you want an assistant?")), says(tr("Dust is free and answers beside the page. Gemini, Copilot, ChatGPT and Claude open beside it, with your own account there.")), who, next];
    } else {
      parts = [title(tr("Keep your settings")), says(tr("With a free account your theme, settings and bookmarks come back on a new computer or after installing Dust again.")),
        button(tr("Make an account"), () => { done(); accountAsk("connect"); }, "primary"), button(tr("Bring things from another browser"), () => { done(); openBringing(); }), button(tr("Start browsing"), done)];
    }
    const dots = el("div", { className: "welcome-dots", role: "img", ariaLabel: tr("Step {0} of {1}", welcomeAt + 1, 3) }, ...[0, 1, 2].map(n => el("i", { className: n === welcomeAt ? "now" : "" })));
    card.replaceChildren(logo(), ...parts, el("div", { className: "welcome-foot" }, dots, ...(last ? [] : [button(tr("Skip"), done, "quiet-link")])));
    if (move) { card.querySelector(".primary").focus(); play(card, [{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], 180); }
  };
  draw();
  return card;
}

// Homepage

/** A private window has no greeting, no sites and no clock: it says what it is, and searches. */
function privateHome(form) {
  const list = (glyph, title, items) => el("div", {}, el("h2", {}, el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), title), el("ul", {}, ...items.map(textContent => el("li", { textContent }))));
  return [el("div", { className: "private-head" }, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE727" }), el("h1", { textContent: tr("Private window") }), el("p", { textContent: tr("No profile, and nothing is kept. When you close it, it's gone.") })),
    form, el("div", { className: "private-facts" },
      list("\uE74D", tr("Dust doesn't save"), [tr("Pages you visit"), tr("Cookies and what sites keep"), tr("Passwords and what you type into forms"), tr("Permissions and bookmarks")]),
      list("\uE7B3", tr("Others may still see it"), [tr("The websites you visit"), tr("Your school or work"), tr("Your internet provider"), tr("Files you download stay on this computer")]))];
}

const hello = () => { const hour = new Date().getHours(); return hour >= 5 && hour < 12 ? tr("Good morning") : hour >= 12 && hour < 18 ? tr("Good afternoon") : tr("Good evening"); };

function tile({ entry, icon }, removable) {
  const open = button("", () => send("open", { url: entry.url }), "open");
  open.title = entry.url;
  const face = el("div", { className: "face" }, icon ? el("img", { src: icon, alt: "", onload: e => { const n = e.target.naturalWidth; if (n < 40) e.target.style.width = e.target.style.height = `${Math.max(16, Math.min(28, n / devicePixelRatio))}px`; } }) : [...entry.title][0]?.toUpperCase() ?? "?");
  open.append(face, el("span", { dir: "auto", textContent: entry.title || entry.url }));
  const node = el("div", { className: "tile" }, open);
  if (removable) {
    const remove = button("\uE8BB", () => send("remove", { kind: "favorites", entry }), "icon remove");
    remove.ariaLabel = remove.title = tr("Remove {0} from bookmarks", entry.title);
    node.append(remove);
  }
  return node;
}
/** Draws the best picture that a site offers in the size of a tile. A tiny one stays as it is, which is less washed out than a stretched one. */
async function sharpen({ host, pictures }) {
  let best = null;
  for (const src of pictures) {
    const image = new Image();
    image.src = src;
    if (!await image.decode().then(() => true, () => false)) continue;
    // Something drawn may have no size of its own.
    const drawn = src.startsWith("data:image/svg"), size = drawn ? 128 : Math.max(image.naturalWidth, image.naturalHeight);
    if (!best || size > best.size) best = { image, size };
    if (size >= 64) break;
  }
  if (!best) return send("sharp_icon", { host, picture: "" });
  const { image, size } = best, side = Math.min(128, size), most = Math.max(image.naturalWidth, image.naturalHeight) || side, w = (image.naturalWidth || side) / most * side, h = (image.naturalHeight || side) / most * side;
  const canvas = el("canvas", { width: side, height: side }), pen = canvas.getContext("2d");
  pen.imageSmoothingQuality = "high";
  pen.drawImage(image, (side - w) / 2, (side - h) / 2, w, h);
  send("sharp_icon", { host, picture: canvas.toDataURL("image/png") });
}

// The sites added by hand

let editing = null, siteIdeas = [];
function editSite(entry) {
  editing = entry;
  $("site-title").textContent = entry ? tr("Edit site") : tr("Add a site");
  $("site-name").value = entry?.title ?? "";
  $("site-url").value = entry?.url ?? "";
  $("site-why").textContent = "";
  $("site-remove").hidden = !entry;
  $("site-look").hidden = !entry;
  $("site-own-picture").hidden = !entry?.picture;
  drawIdeas();
  $("site").showModal();
  $(entry ? "site-name" : "site-url").select();
}
function drawIdeas() {
  const list = $("site-ideas");
  list.hidden = !!editing || !siteIdeas.length;
  list.replaceChildren(...siteIdeas.map(({ entry, icon }) => {
    const pick = button("", () => send("site_put", { old: null, name: entry.title, url: entry.url }));
    pick.append(icon ? el("img", { src: icon, alt: "" }) : el("span", { className: "icon", ariaHidden: "true", textContent: "\uE774" }), el("span", { dir: "auto", textContent: entry.title }));
    pick.title = entry.url;
    return pick;
  }));
}
/** Small enough to keep, and with its own shape where it is transparent. */
async function tinyPicture(file) {
  const picture = await createImageBitmap(file), scale = Math.min(1, 128 / Math.max(picture.width, picture.height));
  const canvas = el("canvas", { width: Math.max(1, Math.round(picture.width * scale)), height: Math.max(1, Math.round(picture.height * scale)) });
  canvas.getContext("2d").drawImage(picture, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/png");
}
$("site-file").onchange = async () => {
  const url = editing?.url, file = $("site-file").files[0];
  $("site-file").value = "";
  if (!url || !file) return;
  try { send("site_picture", { url, picture: await tinyPicture(file) }); }
  catch { $("site-why").textContent = tr("This picture couldn't be read. Try a JPG, PNG or WebP file."); }
};
$("site-picture").onclick = () => $("site-file").click();
$("site-own-picture").onclick = () => send("site_picture", { url: editing.url, picture: null });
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
  const entry = { ...item.entry, picture: item.picture };
  if (item.picture) node.querySelector(".face").classList.add("own");
  node.dataset.url = item.entry.url;
  node.oncontextmenu = e => { e.preventDefault(); e.stopPropagation(); send("tile_menu", { url: entry.url, ...at(e) }); };
  node.onkeydown = e => {
    if (!e.shiftKey || !["ArrowLeft", "ArrowRight"].includes(e.key)) return;
    const to = [...node.parentNode.children].indexOf(node) + (e.key === "ArrowRight" ? 1 : -1) * WAY;
    if (to >= 0) { e.preventDefault(); send("site_place", { url: entry.url, to }); refocus = entry.url; }
  };
  const edit = button("\uE70F", () => editSite(entry), "icon remove");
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
// Sites are carried to another place in the row, and the others make room.
let held = null, refocus = null;
function moveTiles(row, change, skip = held?.node) {
  const from = new Map([...row.children].map(n => [n, n.getBoundingClientRect()]));
  change();
  for (const n of row.children) {
    if (n === skip) continue;
    const a = from.get(n), b = n.getBoundingClientRect();
    if (a && (a.x !== b.x || a.y !== b.y)) play(n, [{ transform: `translate(${a.x - b.x}px, ${a.y - b.y}px)` }, { transform: "none" }], 220);
  }
}
addEventListener("pointerdown", e => {
  const node = e.target.closest?.("#own-sites .tile:not(.add)");
  if (node && e.button === 0 && e.target.closest(".open")) held = { node, id: e.pointerId, x: e.clientX, y: e.clientY, live: false };
});
addEventListener("pointermove", e => {
  if (!held || e.pointerId !== held.id) return;
  const { node } = held, row = node.parentNode;
  if (!row) { held = null; return; }
  if (!held.live) {
    if (Math.hypot(e.clientX - held.x, e.clientY - held.y) < 6) return;
    const r = node.getBoundingClientRect();
    Object.assign(held, { live: true, dx: held.x - r.left, dy: held.y - r.top });
    node.setPointerCapture(e.pointerId);
    node.classList.add("carried");
  }
  const follow = () => {
    node.style.translate = "none";
    const r = node.getBoundingClientRect();
    node.style.translate = `${e.clientX - held.dx - r.left}px ${e.clientY - held.dy - r.top}px`;
  };
  // The place that is nearest to the mouse, wherever the others are moving right now.
  const all = [...row.children].filter(n => !n.classList.contains("add")), g = row.getBoundingClientRect();
  const far = all.map(n => Math.hypot(g.left + n.offsetLeft - row.offsetLeft + n.offsetWidth / 2 - e.clientX, g.top + n.offsetTop - row.offsetTop + n.offsetHeight / 2 - e.clientY)), to = far.indexOf(Math.min(...far));
  const now = all.indexOf(node);
  if (to !== now) moveTiles(row, () => all[to][to > now ? "after" : "before"](node));
  follow();
});
const letGo = e => {
  if (!held || e.pointerId !== held.id) return;
  const { node, live } = held;
  held = null;
  if (!live) return;
  const from = node.style.translate;
  node.style.translate = "";
  node.classList.remove("carried");
  play(node, [{ translate: from }, { translate: "0 0" }], 200);
  addEventListener("click", e => { e.stopPropagation(); e.preventDefault(); }, { capture: true, once: true, signal: AbortSignal.timeout(50) });
  if (e.type === "pointercancel") return send("home");
  send("site_place", { url: node.dataset.url, to: [...node.parentNode.children].indexOf(node) });
};
addEventListener("pointerup", letGo);
addEventListener("pointercancel", letGo);

function shortcutView(mine) {
  if (state.look.shortcuts_layout !== "menu") return mine;
  const summary = el("summary", {}, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE80A" }), tr("Quick links"));
  const menu = el("details", { className: "home-link-launcher" }, summary,
    el("div", { className: "home-link-popup card" }, el("h2", { textContent: tr("Your shortcuts") }), mine,
      el("p", { textContent: tr("Use Add for a new link. The pencil changes a link; Shift and arrow keys reorder it.") })));
  menu.onkeydown = e => { if (e.key === "Escape" && menu.open) { e.preventDefault(); e.stopPropagation(); menu.open = false; summary.focus(); } };
  return menu;
}
addEventListener("pointerdown", e => {
  for (const menu of document.querySelectorAll(".home-link-launcher[open]")) if (!menu.contains(e.target)) menu.open = false;
});
let shownSites = null;
function showHome({ sites: own, room, favorites, frequent, ideas, looked }) {
  if ($("today")) {
    $("today").hidden = !looked || !state.look.screen_time;
    if (looked) $("today").replaceChildren(el("span", { className: "icon", ariaHidden: "true", textContent: "\uE823" }), el("span", { textContent: tr("Screen time today") }), el("b", { textContent: long(looked[0]) }));
  }
  siteIdeas = ideas;
  const sites = $("sites");
  if (!sites) return;
  if (held?.live) return;
  // After a new picture the dialog stays, so that it can be looked at.
  const same = $("site").open && editing && own.find(s => s.entry.url === editing.url && s.entry.title === editing.title && s.picture !== editing.picture);
  if (same) { editing.picture = same.picture; $("site-own-picture").hidden = !same.picture; }
  else if ($("site").open) $("site").close();
  const tiles = (items, removable) => el("div", { className: "tiles" }, ...items.map(i => tile(i, removable)));
  const urls = new Set(own.map(s => s.entry.url));
  const menuOpen = !!document.querySelector(".home-link-launcher[open]");
  const mine = el("div", { className: "tiles", id: "own-sites" }, ...own.map(siteTile), ...(room ? [addTile()] : []));
  const visible = !state.private && state.look.home_shortcuts !== false;
  const position = state.look.shortcuts_position || "under_search", dock = $("home-shortcuts");
  if (dock) {
    dock.dataset.position = position;
    dock.hidden = !visible || position === "under_search";
    dock.classList.toggle("has-menu", state.look.shortcuts_layout === "menu");
    dock.replaceChildren(...(dock.hidden ? [] : [shortcutView(mine)]));
  }
  sites.replaceChildren(...(visible && position === "under_search" ? [shortcutView(mine)] : []), ...(!state.look.home_bookmarks || state.private ? [] : [el("h2", { textContent: tr("Bookmarks") }),
    favorites.length ? tiles(favorites, true) : el("div", { className: "bring-hint" }, el("p", { textContent: tr("Open a site you like and click the star in the address bar to keep it here.") }), ...(state.private || state.profile?.id === "guest" ? [] : [button(tr("Bring them from another browser"), openBringing)]))]),
    ...(frequent.length ? [el("h2", { textContent: tr("Frequently visited") }), tiles(frequent, false)] : []));
  if (menuOpen && document.querySelector(".home-link-launcher")) document.querySelector(".home-link-launcher").open = true;
  // Only a site that has just been added comes in with a movement.
  if (shownSites) own.forEach((s, i) => { if (!shownSites.has(s.entry.url)) play(mine.children[i], [{ opacity: 0, transform: "scale(.9)" }, { opacity: 1, transform: "none" }], 180); });
  shownSites = urls;
  if (refocus) mine.querySelector(`[data-url="${CSS.escape(refocus)}"] .open`)?.focus();
  refocus = null;
}
function showClock() {
  const clock = document.querySelector(".clock");
  if (!clock) return;
  const now = new Date();
  // Writing the same again would still make the page draw it again.
  const say = (node, text) => { if (node.textContent !== text) node.textContent = text; };
  const parts = new Intl.DateTimeFormat(LOCALE, { hour: "2-digit", minute: "2-digit" }).formatToParts(now), part = type => parts.find(p => p.type === type).value.padStart(2, "0");
  say(clock.children[0], part("hour"));
  say(clock.children[1], part("minute"));
  const whole = now.toLocaleTimeString(LOCALE, { hour: "numeric", minute: "2-digit" });
  if (clock.ariaLabel !== whole) clock.ariaLabel = clock.title = whole;
  const greeting = document.querySelector(".now .hello");
  if (greeting) say(greeting, hello());
  say(document.querySelector(".date"), now.toLocaleDateString(LOCALE, { weekday: "long", month: "long", day: "numeric" }));
}
setInterval(showClock, 1000);
/** Dust in the light: drawn once, then only moved, so it costs next to nothing. */
function drawMotes() { document.querySelectorAll(".motes").forEach(drawDepth); }
function drawDepth(canvas) {
  const { clientWidth: w, clientHeight: h } = canvas;
  canvas.width = w * devicePixelRatio;
  canvas.height = h * devicePixelRatio;
  const pen = canvas.getContext("2d");
  pen.scale(devicePixelRatio, devicePixelRatio);
  pen.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--mote");
  // While they move, the small ones are far away and slow, the large ones near.
  const depth = canvas.dataset.depth, some = depth === "all";
  let seed = 7 + 1000 * (Number(depth) || 0);
  const random = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  for (let i = 0; i < (some ? 220 : [110, 70, 36][depth]); i++) {
    // A beam from the top right: most motes are near it, and they thin out away from it.
    const along = random(), spread = (random() + random() + random() - 1.5) * 0.75;
    const x = w * (1.02 - along * 0.75 + spread * 0.45), y = h * (along * 1.05 + spread * 0.5 - 0.05);
    pen.globalAlpha = (0.12 + random() * 0.5) * (1 - along * 0.6);
    pen.beginPath();
    pen.arc(x, y, some ? 0.6 + random() ** 4 * 3.6 : [0.6, 1.1, 1.9][depth] * (1 + random() * [0.6, 0.8, 1.2][depth]), 0, 7);
    pen.fill();
  }
}
// While the window is pulled larger the dust is only stretched. It is drawn anew once that ends.
let motesTimer = 0;
new ResizeObserver(() => { clearTimeout(motesTimer); motesTimer = setTimeout(drawMotes, 120); }).observe($("view"));
// Nobody watches a background behind another window.
const settleAir = () => document.documentElement.classList.toggle("behind", !document.hasFocus());
addEventListener("focus", settleAir);
addEventListener("blur", settleAir);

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
  if (state.private) return page(title, nothing("\uE727", kind === "history" ? tr("Private windows keep no history.") : tr("Private windows save nothing, so there are no bookmarks here.")));
  const list = el("div", { id: "list" });
  const label = kind === "history" ? tr("Search history") : tr("Search bookmarks");
  const search = el("input", { className: "box", placeholder: label, ariaLabel: label });
  search.oninput = () => send("library", { kind, query: search.value });
  const sheet = page(title, search, list);
  if (kind === "history") sheet.querySelector(".head").append(button(tr("Clear history"), () => send("clear_history")));
  send("library", { kind, query: "" });
  return sheet;
}
function showList({ kind, query, items }) {
  showPanelList(kind, query, items);
  const list = $("list");
  if (!list || state.view !== kind) return;
  const row = item => {
    const open = button("", () => send("open", { url: item.url }), "open"), where = address(item.url), site = where.replace(/^(\w+:\/\/)?(www\.)?/, "");
    const sign = el("span", { className: "letter", ariaHidden: "true", textContent: [...site][0]?.toUpperCase() ?? "?" });
    sign.dataset.color = COLORS[1 + [...site.split("/")[0]].reduce((n, c) => (n * 31 + c.codePointAt(0)) % 997, 7) % (COLORS.length - 1)];
    open.append(sign, el("span", { className: "words" }, el("span", { dir: "auto", textContent: item.title || item.url }), el("small", { dir: "auto", textContent: where })));
    if (kind === "history") open.append(el("time", { textContent: new Date(item.at * 1000).toLocaleTimeString(LOCALE, { timeStyle: "short" }) }));
    const remove = icon("\uE711", tr("Remove"), () => send("remove", { kind, entry: item }));
    return el("div", { className: "row" }, open, remove);
  };
  const card = rows => el("div", { className: "card lines" }, ...rows);
  if (kind !== "history") list.replaceChildren(...(items.length ? inFolders(items, rows => card(rows.map(row)), !!query) : []));
  else {
    const days = [];
    for (const item of items) { const day = dayOf(item.at); if (days.at(-1)?.[0] !== day) days.push([day, []]); days.at(-1)[1].push(row(item)); }
    list.replaceChildren(...days.flatMap(([day, rows]) => [el("div", { className: "day", textContent: day }), card(rows)]));
  }
  if (!items.length) list.append(el("div", { className: "empty" }, el("span", { className: "icon", textContent: query ? "\uE721" : ownIcons[kind] }), el("b", { textContent: query ? tr("Nothing matches") : tr("Nothing here.") }),
    el("p", { textContent: query ? tr("Try another word.") : kind === "history" ? tr("Pages you visit are listed here, day by day.") : tr("Open a site you like and click the star in the address bar to keep it here.") })));
}

function showView() {
  // Rebuild only when something this view shows has changed, so typing in it is not lost.
  const { look } = state;
  const key = JSON.stringify([state.active, state.view, state.private,
    { start: [state.welcome, state.favorites, state.favorites_mark, state.settings.used, state.settings.frequent, state.colors.mote, look.clock, look.motes && !state.bare, look.moving && !state.light, look.home_bookmarks, look.home_shortcuts, look.shortcuts_layout, look.shortcuts_position, look.screen_time, look.picture, look.scene, look.dim],
      insecure: state.address, failed: [state.failed, state.address], enough: state.enough, extensions: [state.extensions, state.updating, look.buttons], profiles: [state.profiles, state.start] }[state.view]]);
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
}

// Messages from the program

chrome.webview.addEventListener("message", ({ data }) => {
  if (data.type === "list") return showList(data);
  if (data.type === "home") return showHome(data);
  if (data.type === "guest") return showGuest(data);
  if (data.type === "site_edit") return editSite({ ...data.entry, picture: data.picture });
  if (data.type === "site_refused") { $("site-why").textContent = data.why; $("site-url").focus(); return; }
  if (data.type === "bookmarks") { bookmarks = data.items; return state && showBookmarks(); }
  if (data.type === "media") return showMedia(data.items);
  if (data.type === "extension_pictures") { extensionPictures = data.pictures; shownButtons = ""; return state && showButtons(); }
  if (data.type === "background") { ownPicture = data.picture; const shown = document.querySelector(".backdrop"); syncPanel?.(); if (shown && ownPicture && !state?.look.scene) shown.src = ownPicture; return; }
  if (data.type === "suggestions") { if (offered?.typed === data.typed && !offered.at) offered.fills = data.fills; return; }
  if (data.type === "press") return pressButton(data.name);
  if (data.type === "open_menu") return $("menu").click();
  if (data.type === "article") return showArticle(data.article);
  if (data.type === "source") return showSource(data);
  if (data.type === "tab_icon") { tabIcons.set(data.id, data.icon); if (state) showTabs(); return; }
  if (data.type === "refused") return showRefused(data.kept ? tr("Saved for later") : data.kept === false ? tr("This link can't be saved") : tr("Nothing else opens in focus mode"));
  if (data.type === "rules") { showNotices(data); return showRules(data); }
  if (data.type === "keys") return setKeys(data);
  if (data.type === "key_refused") return keyRefused(data);
  if (data.type === "filters") return showFilters(data);
  if (data.type === "time") return showTime(data);
  if (data.type === "own_at") {
    if (data.page === "settings" && sections[data.part]) openSection(data.part, true);
    if (data.page === "passwords" && vaultParts[data.part]) openVault(data.part);
    if (data.page === "time" && timeParts[data.part]) openTime(data.part);
    return;
  }
  if (data.type === "time_at") return openTime(data.part);
  if (data.type === "passwords") return showLogins(data);
  if (["made", "checkup", "leaks", "locked"].includes(data.type)) return heardVault(data);
  if (data.type === "secret") return showSecret(data);
  if (data.type === "paint_shortcut") return profileShortcut(data.id);
  if (data.type === "memory") return showMemory(data);
  if (data.type === "tasks") return showTasks(data);
  if (data.type === "fonts") return showFonts(data);
  if (data.type === "sharpen") return sharpen(data);
  if (["assist", "assist_page", "assist_end", "assist_models", "assist_forgotten", "assist_talks", "assist_opened"].includes(data.type)) return heardAssist(data);
  if (data.type === "bring") return showBringing(data);
  if (data.type === "rated") return rated(data.ok);
  if (data.type === "settings_at") return openSection(data.section, true);
  if (data.type === "incoming") return showIncoming(data);
  if (data.type === "place_group") return placeGroup(data.group, data.x / devicePixelRatio, data.y / devicePixelRatio);
  if (data.type === "place_tab") return placeTab(data.id, data.x / devicePixelRatio, data.y / devicePixelRatio);
  if (data.type === "focus") { if (data.id === "profile-name") newPerson(); const box = $(data.id); box.focus(); box.select(); return; }
  state = data;
  paint({ ...state.look.style, ...state, tabs: state.look.side_tabs ? "pill" : state.look.style.tabs });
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
  $("tab-list").hidden = !!state.focus;
  turnTabs();
  $("new-tab").hidden = !!state.focus;
  if (!state.focus) showRefused("");
  showFocus();
  showSuggestion();
  $("back").disabled = !state.can_back;
  $("forward").disabled = !state.can_forward;
  $("reload").disabled = !["web", "crashed", "failed"].includes(state.view);
  $("reload").textContent = state.loading ? "\uE711" : "\uE72C";
  $("reload").ariaLabel = $("reload").title = state.loading ? tr("Stop") : tr("Reload");
  $("maximize").textContent = state.maximized ? "\uE923" : "\uE922";
  $("maximize").ariaLabel = state.maximized ? tr("Restore") : tr("Maximize");
  showPeople();
  showButtons();
  showBookmarks();
  showPanel();
  showTools();
  showParts();
  showStore();
  showAddress();
  showTabs();
  showBars();
  showView();
});
const sendHeight = () => send("chrome_height", { height: Math.round($("chrome").getBoundingClientRect().height * devicePixelRatio), panel: Math.round($("panel").getBoundingClientRect().width * devicePixelRatio), side: Math.round($("side").getBoundingClientRect().width * devicePixelRatio), rest: state?.look.side_tabs && state.look.tabs_narrow && !$("side").hidden ? Math.round(parseFloat(getComputedStyle($("side")).getPropertyValue("--narrow")) * devicePixelRatio) : null });
const sizes = new ResizeObserver(sendHeight);
sizes.observe($("chrome"));
sizes.observe($("panel"));
sizes.observe($("side"));
addEventListener("resize", () => fitButtons());
addEventListener("resize", sendHeight); // also when moving to a screen with different scaling
addEventListener("contextmenu", e => { if (!e.target.matches("input")) e.preventDefault(); if (e.target.closest("#strip") && !e.target.closest("button, .tab, #people") || e.target.closest("#side") && !e.target.closest("button, .tab")) return send("frame_menu", at(e)); if (e.target.closest("#toolbar") && !e.target.matches("input")) send("toolbar_menu", { name: e.target.closest("[data-button]")?.dataset.button ?? null, ...at(e) }); });
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => { if (!e.target.matches("input")) e.preventDefault(); });
// Which formats does the graphics card leave to the processor? Asked once, a little after the window is there.
setTimeout(async () => {
  const kinds = { vp9: 'video/webm; codecs="vp09.00.41.08"', av1: 'video/mp4; codecs="av01.0.09M.08"' }, hard = [];
  try {
    for (const [name, contentType] of Object.entries(kinds)) {
      const can = await navigator.mediaCapabilities.decodingInfo({ type: "media-source", video: { contentType, width: 1920, height: 1080, bitrate: 5e6, framerate: 60 } });
      if (!can.powerEfficient) hard.push(name);
    }
    send("hard_films", { hard });
  } catch {}
}, 300);

// How smooth a short animation of the window came out, so that Dust moves only as much as this computer can.
let pacing = 0;
globalThis.watchPace = () => {
  const now = performance.now();
  // The first moments belong to the start, where everything is busy.
  if (!state?.paced || state.bare || document.hidden || now < 15000 || now - pacing < 2000) return;
  pacing = now;
  let first = 0, frames = 0;
  const step = at => {
    if (document.hidden) return;
    first ||= at;
    if (at - first < 240) { frames++; requestAnimationFrame(step); return; }
    const rate = frames / (at - first) * 1000;
    if (rate < 30 || rate >= 45) send("pace", { smooth: rate >= 45 });
  };
  requestAnimationFrame(step);
};
document.addEventListener("transitionrun", e => { if (e.target instanceof HTMLDialogElement || e.target.id === "panel") watchPace(); });
