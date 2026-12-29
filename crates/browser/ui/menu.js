"use strict";
// The popup. Titles and addresses come from websites, so they are only ever inserted as text.
const root = document.getElementById("root");
const send = (cmd, data = {}) => chrome.webview.postMessage({ cmd, ...data });

// Names on the left are ours, or the engine's for a page's own menu.
const glyphs = { sparkle: "\uF4A5",
  add: "\uE710", split: "\uE7A0", splitDown: "\uE7A1", window: "\uE78B", private: "\uE727", focus: "\uE7B3", clock: "\uE823", play: "\uE768", pause: "\uE769", skip: "\uE893", search: "\uE721", favorite: "\uE734", favorite_on: "\uE735", favorites: "\uE728",
  history: "\uE81C", downloads: "\uE896", reader: "\uE736", find: "\uE773", print: "\uE749", save: "\uE74E", settings: "\uE713", keyboard: "\uE765",
  fullscreen: "\uE740", zoom: "\uE71E", reload: "\uE72C", duplicate: "\uE7C4", pin: "\uE718", unpin: "\uE77A", mute: "\uE74F", unmute: "\uE767",
  code: "\uE943", inspectElement: "\uE943", dockRight: "\uE90D", dockBottom: "\uE90E", media: "\uEC4F", extension: "\uEA86", paint: "\uE790", person: "\uE77B", key: "\uE8D7", group: "\uE8EC", ungroup: "\uE8A7", fold: "\uE70E", unfold: "\uE70D", remove: "\uE74D",
  edit: "\uE70F", exit: "\uF3B1", account: "\uE910", behind: "\uE8A7", spell: "\uE8D2", code2: "\uED14", source: "\uE943", translate: "\uF2B7", findEdit: "\uE721", share: "\uE72D", cast: "\uEC15", toolbox: "\uEC7A", tasks: "\uE9D9",
  help: "\uE897", info: "\uE946", bar: "\uE8A4", panel: "\uE90D", addPerson: "\uE8FA", guest: "\uE8D4", people: "\uE716", more: ONWARD,
  home: "\uE80F", restore: "\uE923", maximize: "\uE922", minimize: "\uE921", move: "\uE7C2", size: "\uE744",
  close: "\uE711", undo: "\uE7A7", tab: "\uE737", globe: "\uE774",
  back: RTL ? "\uE72A" : "\uE72B", forward: RTL ? "\uE72B" : "\uE72A", saveAs: "\uE74E", copy: "\uE8C8", cut: "\uE8C6", paste: "\uE77F", pasteAndMatchStyle: "\uE77F", redo: "\uE7A6",
  selectAll: "\uE8B3", openLinkInNewWindow: "\uE8A7", copyLinkLocation: "\uE71B", saveLinkAs: "\uE74E", saveImageAs: "\uE74E", copyImage: "\uE8B9",
  copyImageLocation: "\uE71B", saveMediaAs: "\uE74E", copyVideoFrame: "\uE8B9", loop: "\uE8EE",
};
const icon = name => el("span", { className: "icon", ariaHidden: "true", textContent: glyphs[name] ?? "" });

// Which page of the site's menu is open. It stays while its switches are used.
let sitePage = "";
let shownType = "", turn = 0, space = [1600, 900], openedAt = 0;
const foldedLists = new Set(); // in the list of tabs
const choose = id => send("choose", { turn, id });

const person = ([name, color]) => { const node = el("span", { className: "person", textContent: [...name][0]?.toUpperCase() ?? "?" }); node.dataset.color = color; return node; };
const pinButton = (pin, label) => {
  const node = el("button", { className: "icon pin", title: pin.on ? tr("Unpin from toolbar") : tr("Pin to toolbar"), onclick: () => choose(pin.id), textContent: pin.on ? "\uE841" : "\uE718" });
  node.ariaLabel = tr(pin.on ? "Unpin from toolbar: {0}" : "Pin to toolbar: {0}", label);
  node.ariaPressed = String(pin.on);
  if (pin.off) { node.disabled = true; node.title = tr("Switch it on to pin it"); }
  return node;
};
const line = row => {
  const { id, icon: name, label, keys, disabled, checked, face, image, pin, sub, chip, color, tall, hint } = row;
  if (pin && pin.id !== id) {
    // Two buttons in one row: the thing itself, and its pin.
    return el("div", { className: "pair" }, line({ ...row, pin: null }), pinButton(pin, label));
  }
  const node = el("button", { className: "item", disabled: !!disabled, onclick: () => choose(id) }, face ? person(face) : image ? el("span", { className: "icon" }, el("img", { src: image, alt: "" })) : icon(checked ? "" : name), el("span", { textContent: label, dir: hint || image || face ? "auto" : "" }), el("kbd", { textContent: keys ?? "" }));
  node.role = "menuitem";
  if (checked) node.firstChild.textContent = "\uE73E";
  if (checked !== undefined && !sub) { node.role = "menuitemcheckbox"; node.ariaChecked = String(!!checked); }
  if (color) node.firstChild.dataset.color = color;
  if (tall) node.classList.add("tall");
  if (hint) node.title = hint;
  if (chip) node.lastChild.before(el("span", { className: "chip", textContent: chip }));
  if (sub) {
    node.lastChild.replaceWith(icon("more"));
    node.ariaHasPopup = "menu";
    node.ariaExpanded = "false";
    node.onclick = () => openFly(node, sub, true);
    node.onpointerenter = () => unlessOnTheWay(() => openFly(node, sub), 110);
  }
  if (pin) { node.lastChild.className = "icon"; node.lastChild.textContent = pin.on ? "\uE841" : "\uE718"; node.ariaLabel = label; node.role = "menuitemcheckbox"; node.ariaChecked = String(pin.on); }
  return node;
};
// Keys the person changed show as they are now.
let hints = {};
const keyed = text => text.replace(/ \(([^()]+)\)$/, (all, keys) => !(keys in hints) ? all : hints[keys] ? ` (${hints[keys]})` : "");
// A row of round buttons for what is used most.
const round = ({ id, icon: name, label, keys, disabled }) => { const node = el("button", { className: "round", disabled: !!disabled, title: keys ? `${label} (${keys})` : label, onclick: () => choose(id), textContent: glyphs[name] ?? "" }); node.ariaLabel = label; node.role = "menuitem"; return node; };
const big = ({ id, icon: name, label, keys }) => {
  const node = el("button", { title: keys ? `${label} (${keys})` : label, onclick: () => choose(id) }, icon(name), el("span", { textContent: label }));
  node.role = "menuitem";
  return node;
};
const picture = ({ image, icon: name }) => el("span", { className: "pic" }, image ? el("img", { src: image, alt: "" }) : icon(name));

// The main menu: a column on the right that never moves, and room on its left where the list of one line opens.
let fly = null, flyFrom = null, flyLabel = "", flyTimer = 0;
const soon = (does, ms) => { clearTimeout(flyTimer); flyTimer = setTimeout(does, ms); };
// Where the mouse was during the last moments. The straight way from a line to its list crosses other lines, and those stay quiet meanwhile.
let trail = [];
addEventListener("pointermove", e => { const at = performance.now(); trail = [...trail.filter(p => at - p.at < 120), { x: e.clientX, y: e.clientY, at }]; }, true);
function headsForList() {
  const from = trail[0], to = trail.at(-1);
  if (!fly || !from || from === to || performance.now() - to.at > 90) return false;
  const list = fly.getBoundingClientRect(), left = list.left < to.x, edge = left ? list.right : list.left, done = to.x - from.x;
  // It has to come nearer, and to arrive somewhere between the top and the bottom of the list.
  if (left ? done > -2 : done < 2) return false;
  const y = to.y + (to.y - from.y) / done * (edge - to.x);
  return y > list.top - 40 && y < list.bottom + 40;
}
const unlessOnTheWay = (does, ms) => soon(() => headsForList() ? unlessOnTheWay(does, 60) : does(), ms);
let byKeys = false;
addEventListener("keydown", () => { byKeys = true; }, true);
addEventListener("pointermove", () => { byKeys = false; }, true);
function closeFly(back) {
  clearTimeout(flyTimer);
  if (!fly) return;
  fly.remove();
  flyFrom.ariaExpanded = "false";
  if (back) flyFrom.focus();
  fly = flyFrom = null;
  flyLabel = "";
  measure();
}
function openFly(from, sub, enter) {
  clearTimeout(flyTimer);
  if (flyFrom !== from) {
    const first = !fly;
    if (fly) { fly.remove(); flyFrom.ariaExpanded = "false"; }
    fly = el("div", { className: "pane fly", role: "menu" }, ...listOf(sub));
    fly.ariaLabel = flyLabel = from.querySelector("span:not(.icon):not(.person)").textContent;
    fly.onpointerenter = () => clearTimeout(flyTimer);
    flyFrom = from;
    from.ariaExpanded = "true";
    root.prepend(fly);
    // Beside its line, and never past the edges of the menu.
    const main = root.querySelector(".main").getBoundingClientRect(), at = from.getBoundingClientRect().top - 6;
    fly.style.maxHeight = `${main.height}px`;
    fly.style.top = `${Math.round(Math.max(0, Math.min(at, main.height - fly.getBoundingClientRect().height)))}px`;
    measure();
    // Moving on to the next line, or coming from the keyboard, shows its list at once.
    if (first && !byKeys) for (const part of fly.children) play(part, [{ opacity: 0, transform: `translateX(${6 * WAY}px)` }, { opacity: 1, transform: "none" }], 130);
  }
  if (enter) fly.querySelector(".item:enabled")?.focus();
}

const about = (head, text, pin) => el("div", { className: "about" }, person(head), el("b", { textContent: head[0] }), el("span", { textContent: text }), ...(pin ? [pinButton(pin, tr("Profile"))] : []));
const listOf = ({ groups, head, about: text, head_pin }) => {
  const parts = groups.map(items => el("div", { className: "group" }, ...(items.title ? [el("div", { className: "title", textContent: items.title })] : []), ...(items.rows ?? items).map(line)));
  if (head) parts.unshift(about(head, text, head_pin));
  return parts;
};

// What the engine adds to the typed words stands out, as that is what there is to read.
const completed = ({ title, typed }) => typed && title.toLowerCase().startsWith(typed.toLowerCase()) ? [title.slice(0, typed.length), el("b", { textContent: title.slice(typed.length) })] : [title];

const shows = {
  form_fill({rows,width,host}) {
    root.role="menu";root.ariaLabel=tr("Saved form suggestions");
    const list=el("div",{className:"form-fill"});list.style.width=`${Math.max(260,Math.min(width/devicePixelRatio,420))}px`;
    list.append(el("small",{textContent:host}));
    const action=(node,doIt)=>{
      let used=false;const activate=()=>{if(!used){used=true;doIt()}};
      node.onclick=activate;
      node.onpointerdown=e=>{if(e.button===0){e.preventDefault();activate()}};
      node.onkeydown=e=>{if(e.key==="Enter"||e.key===" "){e.preventDefault();activate()}};
      return node;
    };
    for(const row of rows) {
      const fill=el("button",{className:"item",role:"menuitem",onclick:()=>choose(row.id)},icon("person"),el("span",{textContent:row.value,dir:"auto"}));
      const removeLabel = tr(row.address ? "Remove saved address" : "Remove suggestion");
      const remove=el("button",{className:"icon",ariaLabel:removeLabel,title:removeLabel,textContent:"\uE711",onclick:()=>send("form_remove",{turn,id:row.id})});
      action(fill,()=>choose(row.id));action(remove,()=>send("form_remove",{turn,id:row.id}));
      list.append(el("div",{className:"form-fill-row"},fill,remove));
    }
    return [list];
  },
  save_password({host,user,new: fresh}) {
    root.role = "dialog";root.ariaLabel = tr("Save password");
    const name = el("input", {className:"box",value:user,ariaLabel:tr("Name"),autocomplete:"off"});
    const reply = (allow, never=false) => send("save_password",{turn,user:name.value,allow,never});
    const form = el("form", {className:"password-save"},
      el("div",{className:"head"},icon("key"),el("b",{textContent:host})),
      el("p",{textContent:tr(fresh?"Let Dust remember this password?":"Change the saved password of this site to the new one?")}),
      name,el("p",{className:"secret-placeholder",textContent:"••••••••••",ariaLabel:tr("Password")}),
      el("div",{className:"actions"},
        el("button",{type:"button",textContent:tr("Never here"),onclick:()=>reply(false,true)}),
        el("button",{type:"button",textContent:tr("Not now"),onclick:()=>reply(false)}),
        el("button",{type:"submit",className:"primary",textContent:tr(fresh?"Save":"Update")})));
    form.onsubmit=e=>{e.preventDefault();reply(true)};
    return [form];
  },
  main({ top, sections, foot }) {
    root.role = "menu";
    root.className = "flies";
    const step = (id, text, label, off) => el("button", { className: text.length > 1 ? "" : "icon", textContent: text, title: keyed(label), ariaLabel: label, disabled: !!off, onclick: () => choose(id) });
    const parts = sections.flatMap(({ title, rows, zoom, zooms }) => [el("h2", { textContent: title }),
      ...(zoom ? [el("div", { className: "block zoom" }, icon("zoom"), el("span", { className: "name", textContent: tr("Zoom") }),
        step(7, "\uE738", tr("Zoom out (Ctrl+Minus)"), !zooms), step(8, zoom, tr("Actual size (Ctrl+0)"), !zooms), step(6, "\uE710", tr("Zoom in (Ctrl+Plus)"), !zooms), el("i"), step(15, "\uE740", tr("Full screen (F11)")))] : []),
      el("div", { className: "block" }, ...rows.map(line))]);
    if (top.length) parts.unshift(el("div", { className: "top" }, ...top.map(big)));
    // The last line always shows; on a low screen the rest moves behind it.
    const main = el("div", { className: "pane main" }, el("div", { className: "scroll" }, ...parts), el("div", { className: "foot" }, ...foot.map(line)));
    // Resting on a line without a list closes the open one, but not while the mouse only passes on its way there.
    main.onpointerover = e => { const row = e.target.closest(".item"); if (fly && row && !row.ariaHasPopup) unlessOnTheWay(closeFly, 260); };
    return [main];
  },
  menu({ top = [], groups, zoom, bottom = [], head, head_pin, title, about: text, strip, page }) {
    root.role = "menu";
    const parts = listOf({ groups, head, about: text, head_pin });
    if (title) parts.unshift(el("div", { className: "title", textContent: title }));
    if (strip?.length) parts.unshift(el("div", { className: "strip" }, ...strip.map(round)));
    root.classList.toggle("page", !!page);
    if (top.length) parts.unshift(el("div", { className: "top" }, ...top.map(big)));
    if (zoom) {
      const step = (id, text, label) => el("button", { className: text.length > 1 ? "" : "icon", textContent: text, title: keyed(label), ariaLabel: label, onclick: () => choose(id) });
      parts.push(el("div", { className: "zoom" }, icon("zoom"), el("span", { className: "name", textContent: tr("Zoom") }),
        step(7, "\uE738", tr("Zoom out (Ctrl+Minus)")), step(8, zoom, tr("Actual size (Ctrl+0)")), step(6, "\uE710", tr("Zoom in (Ctrl+Plus)"))));
    }
    if (bottom.length) parts.push(el("div", { className: "bottom" }, ...bottom.map(big)));
    return parts;
  },
  extensions({ rows, all }) {
    root.role = "dialog";
    const close = el("button", { className: "icon", textContent: "\uE711", title: tr("Close"), ariaLabel: tr("Close"), onclick: () => send("close") });
    const list = rows.map(r => {
      const open = el("button", { className: "open", title: r.opens ? tr("Open {0}", r.name) : r.name, onclick: () => choose(r.opens ? r.id : 2) }, el("span", { className: "icon" }, r.image ? el("img", { src: r.image, alt: "" }) : glyphs.extension), el("span", { className: "name", dir: "auto", textContent: r.name }), el("small", { textContent: r.on ? r.reach : tr("Off") }));
      return el("div", { className: `extension${r.on ? "" : " off"}` }, open, flipOf(tr("{0} is on", r.name), r.on, () => choose(r.switch)), pinButton(r.pin, r.name));
    });
    const foot = [[tr("Discover more extensions"), "globe", 1], [tr("Manage extensions"), "settings", 2]].map(([label, icon, id]) => line({ id, icon, label }));
    foot.forEach(node => node.removeAttribute("role"));
    return [el("div", { className: "extensions" }, el("div", { className: "head" }, el("h2", { textContent: tr("Extensions") }), close),
      ...(rows.length ? [el("div", { className: "allow" }, el("b", { textContent: tr("Allow extensions") }), flipOf(tr("Allow extensions"), rows.some(r => r.on), () => choose(all))), el("div", { className: "sheet" }, ...list)] : [nothing("\uEA86", tr("No extensions yet. They can block ads, check your spelling and more."))]),
      el("div", { className: "group" }, ...foot))];
  },
  form({ label, name, color, palette = [], groups }) {
    root.role = "dialog";
    const box = el("input", { className: "box", dir: "auto", value: name, placeholder: label, ariaLabel: label, maxLength: 200, autocomplete: "off", spellcheck: false });
    const edit = () => send("edit", { turn, name: box.value, color: color ?? "" });
    box.oninput = edit;
    box.onkeydown = e => { if (e.key === "Enter") send("close"); };
    const dots = palette.map(c => {
      const dot = el("button", { title: tr(c), ariaLabel: tr("Color {0~}", c), onclick: () => { color = c; dots.forEach(d => { d.ariaPressed = String(d === dot); }); edit(); } });
      dot.dataset.color = c;
      dot.ariaPressed = String(c === color);
      return dot;
    });
    return [el("div", { className: "form" }, box, ...(dots.length ? [el("div", { className: "dots" }, ...dots)] : [])), ...groups.map(items => el("div", { className: "group" }, ...items.map(line)))];
  },
  suggestions({ rows, width }) {
    root.role = "listbox";
    root.style.width = `${width / devicePixelRatio}px`;
    return rows.map((r, i) => {
      const node = el("div", { className: `row${i ? "" : " marked"}` }, picture(r), el("span", { dir: "auto" }, ...completed(r)), el("span", { className: "detail", textContent: r.detail }));
      if (r.tab) node.append(el("span", { className: "chip", textContent: tr("Switch to tab") }));
      node.role = "option";
      // On press, before the address bar can lose the keyboard.
      node.onpointerdown = e => { if (e.button === 0) { e.preventDefault(); choose(r.id); } };
      return node;
    });
  },
  // The accounts for a box that was clicked. The keyboard stays in the box until the down arrow is pressed.
  accounts({ rows, host, manage, suggest }) {
    root.role = "menu";
    const pick = (node, id) => { node.role = "menuitem"; node.onpointerdown = e => { if (e.button === 0) { e.preventDefault(); choose(id); } }; node.onkeydown = e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); choose(id); } }; return node; };
    const fresh = suggest ? [el("div", { className: "group" }, pick(el("button", { className: "item" }, icon("key"), el("span", { textContent: tr("Suggest a strong password") }), el("kbd")), suggest))] : [];
    return [el("div", { className: "title", textContent: rows.length ? tr("Sign in to {0}", host) : host }), ...fresh,
      el("div", { className: "group", hidden: !rows.length }, ...rows.map(r => pick(el("button", { className: "account" }, icon("key"), el("span", { textContent: r.user, dir: "auto" }), el("small", { textContent: "\u2022".repeat(8) })), r.id))),
      el("div", { className: "group" }, pick(el("button", { className: "item" }, icon("settings"), el("span", { textContent: tr("Saved passwords") }), el("kbd")), manage))];
  },
  // The dark squares of the code have to stay dark, so it always stands on white.
  code({ rows, host }) {
    root.role = "dialog";
    const size = rows.length + 8, scale = Math.max(4, Math.floor(224 / size)), canvas = el("canvas", { width: size * scale, height: size * scale });
    const pen = canvas.getContext("2d");
    pen.fillStyle = "#fff"; pen.fillRect(0, 0, canvas.width, canvas.height); pen.fillStyle = "#14121f";
    rows.forEach((row, y) => [...row].forEach((bit, x) => { if (bit === "1") pen.fillRect((x + 4) * scale, (y + 4) * scale, scale, scale); }));
    canvas.ariaLabel = tr("QR code for {0}", host); canvas.role = "img";
    return [el("div", { className: "code" }, canvas, el("b", { textContent: host }), el("p", { textContent: tr("Point the camera of a phone at it to open the page there.") }),
      el("div", { className: "actions" }, el("button", { className: "primary", textContent: tr("Copy link"), onclick: () => choose(1) }), el("button", { textContent: tr("Close"), onclick: () => send("close") })))];
  },
  // Downloads. The rows stay and only what changed in them is written again, so nothing moves under the mouse.
  files({ files, asked }) {
    root.role = "dialog";
    root.ariaLabel = tr("Downloads");
    fileRows.clear();
    fileList = el("div", { className: "list" });
    const act = (glyph, label, what) => { const b = el("button", { className: "icon", title: label, textContent: glyph, onclick: () => send("file", { turn, id: 0, act: what }) }); b.ariaLabel = label; return b; };
    const node = el("div", { className: "files" }, el("div", { className: "head" }, el("b", { textContent: tr("Downloads") }), act("\uE838", tr("Open folder"), "folder"), act("\uE8A7", tr("Show all downloads"), "all")), fileList);
    openedByItself = !asked;
    fillFiles(files);
    return [node];
  },
  // What a group has in it. It never has the keyboard, so a line is chosen on press.
  peek({ name, color, rows }) {
    root.role = "menu";
    const head = el("div", { className: "title kept" }, el("i"), el("span", { dir: "auto", textContent: name }));
    head.dataset.color = color;
    return [el("div", { className: "tabs peek" }, head, ...(rows.length ? rows.map(r => {
      const node = el("button", { className: "row", title: r.title }, picture({ image: r.image, icon: "globe" }), el("span", { dir: "auto", textContent: r.title }), el("span", { className: "detail", textContent: r.detail === r.title ? "" : r.detail }));
      node.role = "menuitem";
      node.onpointerdown = e => { if (e.button === 0) { e.preventDefault(); choose(r.id); } };
      return node;
    }) : [nothing("\uE8A5", tr("This group has no pages yet."))]))];
  },
  groups({ groups }) {
    root.role = "dialog";
    const box = el("input", { className: "box", placeholder: tr("Search groups and their tabs"), ariaLabel: tr("Search groups and their tabs"), autocomplete: "off", spellcheck: false });
    const list = el("div");
    let marked = 0;
    const mark = by => {
      const rows = [...list.querySelectorAll(".row")];
      marked = rows.length ? (marked + by + rows.length) % rows.length : 0;
      rows.forEach((r, i) => r.classList.toggle("marked", i === marked));
      rows[marked]?.scrollIntoView({ block: "nearest" });
    };
    const fill = () => {
      const words = box.value.toLowerCase().split(/\s+/).filter(Boolean), has = text => words.every(w => text.toLowerCase().includes(w));
      list.replaceChildren(...groups.flatMap(g => {
        const tabs = words.length ? g.tabs.filter(t => has(`${t.title} ${t.detail}`)) : [];
        if (!has(g.name) && !tabs.length) return [];
        const node = el("button", { className: "row", tabIndex: -1, onclick: () => choose(g.id) }, el("span", { className: "pic" }, el("i")), el("span", { dir: "auto", textContent: g.name }), el("span", { className: "detail", textContent: g.tabs.slice(0, 3).map(t => t.title).join(" · ") }), el("span", { className: "chip", textContent: g.tabs.length }));
        node.dataset.color = g.color;
        return [node, ...tabs.slice(0, 6).map(t => el("button", { className: "row inner", tabIndex: -1, onclick: () => choose(t.id) }, picture({ image: t.image, icon: "globe" }), el("span", { dir: "auto", textContent: t.title }), el("span", { className: "detail", textContent: t.detail })))];
      }));
      if (!list.children.length) list.append(nothing("\uE721", tr("No group matches.")));
      marked = 0;
      mark(0);
    };
    box.oninput = () => { fill(); measure(); };
    box.onkeydown = e => {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); e.stopPropagation(); mark(e.key === "ArrowDown" ? 1 : -1); }
      if (e.key === "Enter") { e.preventDefault(); list.querySelector(".marked")?.click(); }
    };
    fill();
    return [el("div", { className: "tabs" }, box, list)];
  },
  tabs({ tabs, closed = [], side, twice, sites, tidy }) {
    root.role = "dialog";
    const box = el("input", { className: "box", placeholder: tr("Search tabs"), ariaLabel: tr("Search tabs"), autocomplete: "off", spellcheck: false });
    const list = el("div");
    let marked = 0;
    const mark = by => {
      const rows = [...list.querySelectorAll(".row")];
      marked = rows.length ? (marked + by + rows.length) % rows.length : 0;
      rows.forEach((r, i) => r.classList.toggle("marked", i === marked));
      rows[marked]?.scrollIntoView({ block: "nearest" });
    };
    const fill = () => {
      const words = box.value.toLowerCase().split(/\s+/).filter(Boolean), fits = t => words.every(w => `${t.title} ${t.detail ?? ""}`.toLowerCase().includes(w));
      const found = tabs.filter(fits), gone = closed.map((c, i) => ({ ...c, id: 2 ** 40 + 100 + i })).filter(fits);
      // While something is searched for, both lists are open.
      const part = (name, label, rows) => {
        if (!rows.length) return [];
        const open = words.length > 0 || !foldedLists.has(name);
        const head = el("button", { className: "fold", tabIndex: -1, onclick: () => { foldedLists[foldedLists.has(name) ? "delete" : "add"](name); fill(); measure(); box.focus(); } }, el("span", { textContent: label }), icon(open ? "fold" : "unfold"));
        head.ariaExpanded = String(open);
        return [head, ...(open ? rows : [])];
      };
      const others = gone.map(c => el("button", { className: "row", tabIndex: -1, onclick: () => choose(c.id) }, picture({ image: c.image, icon: "globe" }), el("span", { dir: "auto", textContent: c.title }), el("span", { className: "detail", textContent: c.detail }), el("span", { className: "detail", textContent: ago(c.at) })));
      list.replaceChildren(...part("open", tr("Open tabs"), found.map(t => {
        const node = el("button", { className: "row", tabIndex: -1, onclick: () => choose(t.id) }, picture({ image: t.image, icon: "globe" }), el("span", { dir: "auto", textContent: t.title }), el("span", { className: "detail", textContent: t.detail ?? "" }));
        if (t.active) node.append(el("span", { className: "chip", textContent: tr("This tab") }));
        const close = el("button", { className: "icon shut", tabIndex: -1, textContent: "\uE711", title: tr("Close tab"), ariaLabel: tr("Close {0}", t.title), onclick: () => send("close_tab", { turn, id: t.id }) });
        return el("div", { className: "held" }, node, close);
      })), ...part("closed", tr("Recently closed"), others));
      if (!found.length && !others.length) list.append(nothing("\uE721", tr("No tab matches.")));
      marked = 0;
      mark(0);
    };
    box.oninput = () => { fill(); measure(); };
    box.onkeydown = e => {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); e.stopPropagation(); mark(e.key === "ArrowDown" ? 1 : -1); }
      if (e.key === "Enter") { e.preventDefault(); list.querySelector(".marked")?.click(); }
    };
    fill();
    const n = 2 ** 40, ways = [{ id: n, icon: "panel", label: tr("Tabs at the side"), checked: !!side }];
    if (tidy && sites) ways.push({ id: n + 1, icon: "group", label: tr("Group tabs of the same site") });
    if (tidy && twice) ways.push({ id: n + 2, icon: "remove", label: tr("Close duplicate tabs"), keys: String(twice) });
    return [el("div", { className: "tabs" }, ...ways.map(line), box, list)];
  },
  site(data) {
    root.role = "dialog";
    const { host, security, rights: list, is_private: hidden, stale, https, bad_certificate, certificate: c, cookies, tracking, ads } = data;
    const go = name => { sitePage = name; const from = root.firstChild; from.replaceWith(draw()); const node = root.firstChild; if (!byKeys) play(node, [{ opacity: 0, transform: `translateX(${(name ? 8 : -8) * WAY}px)` }, { opacity: 1, transform: "none" }], 140); node.querySelector(".back, .way")?.focus(); measure(); };
    const close = () => el("button", { className: "icon", textContent: "\uE711", title: tr("Close"), ariaLabel: tr("Close"), onclick: () => send("close") });
    const way = (name, label, note, does, end = ONWARD) => el("button", { className: "way", onclick: does }, el("span", { className: "icon", ariaHidden: "true", textContent: name }), el("span", { className: "words" }, el("span", { textContent: label }), ...(note ? [el("small", { textContent: note })] : [])), el("span", { className: "icon end", ariaHidden: "true", textContent: end }));
    const safe = security === "secure" ? ["\uE72E", tr("Connection is secure")] : security === "local" ? ["\uE7F8", tr("This page comes from this computer")] : security === "none" ? ["\uE895", tr("Checking the connection")] : ["\uE7BA", tr("Connection isn't secure")];
    const why = { secure: tr("What you send and receive is encrypted, so nobody on the way can read or change it. That doesn't prove the site is honest, so check that its name is the one you expect."),
      local: tr("Nothing is sent over the internet to show it, so it needs no encryption."), none: tr("The page is still loading, or it couldn't be opened."),
      insecure: bad_certificate ? tr("The site couldn't prove who it is, so it may be an impostor. Don't enter passwords or card numbers.")
        : https ? tr("The site uses encryption, but part of this page failed the security check. Don't enter passwords or card numbers.")
        : tr("Others on the way can read or change what you send. Don't enter passwords or card numbers.") }[security];
    const cookiesOf = n => n === 1 ? tr("1 cookie") : n ? tr("{0} cookies", n) : tr("No cookies");
    const amount = cookies === null ? "" : cookiesOf(cookies.reduce((n, s) => n + s.count, 0));
    const isOn = r => r.now ?? r.kind === "Sound";
    const note = r => r.now === null ? r.kind === "Sound" ? tr("On, as usual") : tr("Asks first")
      : r.brief ? r.now ? tr("Allowed until this tab closes") : tr("Blocked until this tab closes")
      : !r.own ? tr("Blocked for all sites") : !r.now ? tr("Blocked") : r.used ? tr("Allowed, last used {0}", ago(r.used)) : tr("Allowed");
    const reload = () => stale ? [el("div", { className: "stale" }, el("span", { textContent: tr("Reload the page to apply this") }), el("button", { className: "primary", textContent: tr("Reload"), onclick: () => choose(3) }))] : [];
    const head = (title, back) => el("div", { className: "head" }, ...(back ? [el("button", { className: "icon back", textContent: glyphs.back, title: tr("Back"), ariaLabel: tr("Back"), onclick: () => go("") })] : []), el("h2", { textContent: title }), close());
    const pages = {
      ""() {
        const set = list.filter(r => r.now !== null || r.own);
        const row = r => {
          const [name, glyph] = rights[r.kind];
          const flip = flipOf(name, isOn(r), () => choose(100 + r.at));
          return el("div", { className: "right" }, el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("span", { className: "words" }, el("span", { textContent: name }), el("small", { textContent: note(r) })),
            ...(r.own || r.brief ? [el("button", { className: "icon undo", textContent: "\uE7A7", title: r.kind === "Sound" ? tr("Back to the usual: on") : tr("Back to the usual: ask first"), ariaLabel: tr("{0~}: back to the usual", name), onclick: () => choose(200 + r.at) })] : []), flip);
        };
        const shieldRow = () => {
          const flip = flipOf(tr("Block ads on this site"), ads.on, () => choose(50));
          const note = !ads.on ? tr("Off for this site") : ads.stopped ? tr("{0} stopped on this page", ads.stopped) : tr("Nothing to stop on this page");
          return el("div", { className: "right" }, el("span", { className: "icon", ariaHidden: "true", textContent: "\uF140" }), el("span", { className: "words" }, el("span", { textContent: tr("Ads and unwanted pages") }), el("small", { textContent: note })), flip);
        };
        const first = way(safe[0], safe[1], security === "insecure" ? why : "", () => go("connection"));
        if (security === "insecure") first.classList.add("danger");
        return [head(host), el("div", { className: "group" }, first),
          el("div", { className: "group" }, ...(set.length ? [el("div", { className: "title", textContent: tr("Permissions of this site") }), ...set.map(row)] : []), ...reload(), way("\uE8D7", tr("All permissions"), set.length ? "" : tr("Nothing special allowed or blocked"), () => go("rights"))),
          ...(ads ? [el("div", { className: "group" }, shieldRow())] : []),
          el("div", { className: "group" }, way("\uE964", tr("Cookies and site data"), amount, () => go("cookies")), way("\uEA18", tr("Tracking prevention"), tr("{0~} for all sites", tracking), () => choose(2), "\uE713"))];
      },
      connection() {
        const day = seconds => new Date(seconds * 1000).toLocaleDateString(LOCALE, { year: "numeric", month: "long", day: "numeric" });
        const facts = !c ? [] : [[tr("Certificate for"), c.subject || tr("Not stated")], [tr("Issued by"), c.issuer || tr("Not stated")], [tr("Valid"), tr("{0} to {1}", day(c.valid_from), day(c.valid_to))], [tr("Encryption"), [c.protocol, c.cipher.replaceAll("_", "-")].filter(Boolean).join(", ")]];
        return [head(tr("Connection"), true), el("div", { className: `verdict ${security}` }, el("span", { className: "icon", ariaHidden: "true", textContent: safe[0] }), el("b", { textContent: safe[1] }), el("p", { textContent: why })),
          ...(facts.length ? [el("dl", {}, ...facts.flatMap(([name, value]) => [el("dt", { textContent: name }), el("dd", { textContent: value })]))] : [])];
      },
      rights() {
        const row = r => {
          const [name, glyph] = rights[r.kind], sound = r.kind === "Sound";
          const chosen = r.own || r.brief ? r.now ? 1 : 2 : 0;
          const group = segmented(name, [[0, usually(r.kind)], ...(sound ? [] : [[1, tr("Allow")]]), [2, sound ? tr("Off") : tr("Block")]], n => choose(300 + r.at * 3 + n)).mark(chosen);
          const allow = group.querySelector("[data-value='1']");
          if (allow && !r.possible) { allow.disabled = true; allow.title = tr("Only over a secure connection"); }
          return el("div", { className: "right" }, el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("span", { className: "words" }, el("span", { textContent: name }), ...(r.now === false && !r.own && !r.brief ? [el("small", { textContent: tr("Blocked for all sites") })] : [])), group);
        };
        return [head(tr("Permissions"), true), el("div", { className: "group" }, ...list.map(row)), ...reload(), el("p", { textContent: hidden ? tr("Private windows forget these when the tab closes.") : tr("They are kept for this site, in this profile.") }),
          el("div", { className: "group" }, way("\uE713", tr("Settings for all sites"), "", () => choose(1), "\uE8A7"))];
      },
      cookies() {
        const clear = el("button", { className: "primary", textContent: tr("Delete and reload"), onclick: () => { if (performance.now() - openedAt > 400) choose(4); } });
        return [head(tr("Cookies and site data"), true), el("p", { textContent: `${amount || tr("Counting the cookies")}. ${tr("A site uses them, and files it stores here, to remember you: your sign-in, your basket, your choices.")}` }),
          ...(cookies?.length ? [el("ul", { className: "group cookiesites", ariaLabel: tr("Sites with cookies on this page") }, ...cookies.map((s, at) => {
            const drop = el("button", { className: "icon", textContent: "\uE74D", title: tr("Delete the cookies of {0}", s.name), ariaLabel: tr("Delete the cookies of {0}", s.name), onclick: () => { drop.disabled = true; choose(1000 + at); } });
            return el("li", { className: "right" }, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE774" }), el("span", { className: "words" }, el("bdi", { textContent: s.name, title: s.name }), el("small", { textContent: s.own ? `${tr("This site")} \u00b7 ${cookiesOf(s.count)}` : cookiesOf(s.count) })), ...(s.own ? [] : [drop]));
          }))] : []), ...reload(),
          el("p", { textContent: tr("The button deletes only those of this site, and signs you out of {0}. What you typed into the page and didn't send is lost.", host) }), el("div", { className: "actions" }, clear)];
      },
    };
    const draw = () => el("div", { className: "sitemenu" }, ...pages[sitePage]());
    return [draw()];
  },
  focus(data) {
    root.role = "dialog";
    const close = el("button", { className: "icon", textContent: "\uE711", title: tr("Close"), ariaLabel: tr("Close"), onclick: () => send("close") });
    const head = title => el("div", { className: "head" }, el("h2", { textContent: title }), close);
    const sounds = sound => {
      const row = segmented(tr("Calm sound"), ["None", "Rain", "Waves", "Deep noise"].map((name, i) => [i, tr(name)]), i => { row.mark(i); calmSound(data.on && !data.over && !data.paused ? i : 0); choose(3000 + i); }, "sounds").mark(sound);
      return [el("div", { className: "title", textContent: tr("Calm sound") }), row];
    };
    const page = el("button", { textContent: tr("Statistics and settings"), onclick: () => choose(2002) });
    if (data.on) {
      const { goal, ends, over, sites, later, paused, resting, round, rounds, whole } = data;
      const left = el("div", { className: "left" }), about = el("div", { className: "phase", textContent: over ? tr("Take a break before you go on.") : [resting ? tr("Break") : rounds > 1 ? tr("Round {0} of {1}", round, rounds) : "", paused ? tr("Paused") : ""].filter(Boolean).join(" \u00b7 ") });
      const dial = el("div", { className: `dial${resting ? " resting" : ""}${paused || over ? " still" : ""}` }, left, about);
      const tick = () => {
        const ms = over ? 0 : paused ? data.left : ends ? Math.max(0, ends - Date.now()) : null, s = Math.ceil((ms ?? 0) / 1000);
        left.textContent = ms === null ? "\u221e" : over ? tr("Time is up") : `${s >= 3600 ? Math.floor(s / 3600) + ":" : ""}${String(Math.floor(s % 3600 / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
        left.ariaLabel = ms === null ? tr("No time limit") : left.textContent;
        dial.style.setProperty("--part", ms === null ? 1 : over ? 1 : Math.min(1, ms / whole));
        if (!paused && !over && ends) setTimeout(() => { if (left.isConnected) tick(); }, 1000 - (Date.now() % 1000));
      };
      tick();
      const press = (glyph, label, id, className = "") => { const b = el("button", { className, onclick: () => choose(id) }); b.append(icon(glyph), el("span", { textContent: label })); return b; };
      return [el("div", { className: "focuscard" }, head(goal || tr("Focusing")), dial,
        ...(over ? [] : [el("div", { className: "more" }, press(paused ? "play" : "pause", paused ? tr("Resume") : tr("Pause"), 2000), ...(rounds > 1 ? [press("skip", resting ? tr("End the break") : tr("Take the break now"), 2001)] : []))]),
        el("div", { className: "more" }, el("button", { textContent: tr("5 more minutes"), onclick: () => choose(5) }), el("button", { textContent: tr("15 more minutes"), onclick: () => choose(15) })),
        ...sounds(data.sound),
        ...(sites.length ? [el("p", { textContent: tr("Stays on {0}", sites.join(RTL ? "، " : ", ")) })] : []),
        ...(later.length ? [el("div", { className: "title", textContent: tr("Open when you leave") }), ...later.map(({ host, url }, i) => {
          const drop = el("button", { className: "icon", textContent: "\uE711", title: tr("Don't open this one"), ariaLabel: tr("Don't open {0}", host), onclick: () => choose(1000 + i) });
          return el("div", { className: "waits" }, icon("globe"), el("span", { textContent: host, title: url }), drop);
        })] : []),
        el("div", { className: "actions" }, page, el("button", { className: "primary", textContent: tr("Leave focus mode"), onclick: () => choose(1) })))];
    }
    let { minutes } = data;
    const goal = el("input", { className: "box", placeholder: tr("What are you working on? (optional)"), ariaLabel: tr("What are you working on?"), maxLength: 80, autocomplete: "off", spellcheck: false });
    const own = el("input", { className: "box own", type: "number", min: 1, max: 480, placeholder: tr("Other"), ariaLabel: tr("Another number of minutes") });
    const usual = [15, 25, 50, 90, 0];
    const times = usual.map(n => el("button", { textContent: n ? String(n) : tr("No limit"), ariaLabel: n ? tr("{0} minutes", n) : tr("No time limit"), onclick: () => { minutes = n; own.value = ""; mark(); } }));
    const mark = () => times.forEach((b, i) => { b.ariaPressed = String(usual[i] === minutes && !own.value); });
    if (!usual.includes(minutes)) own.value = minutes;
    own.oninput = () => { minutes = Math.max(1, Math.min(480, Math.round(Number(own.value)) || 25)); mark(); };
    mark();
    const flip = (label, text, on) => { const node = flipOf(label, on, () => { node.ariaChecked = String(node.ariaChecked !== "true"); }); return [node, el("div", { className: "right" }, el("span", { className: "words" }, el("span", { textContent: label }), el("small", { textContent: text })), node)]; };
    const [stay, stayRow] = flip(data.host ? tr("Stay on {0}", data.host) : tr("Stay on the first site I open"), tr("Ask before any other site opens"), data.stay), [hush, hushRow] = flip(tr("Mute the other tabs"), tr("Their sound comes back afterwards"), data.hush), [plain, plainRow] = flip(tr("Put buttons and bookmarks away"), tr("Only the address and the menu stay"), data.plain);
    let { rounds, rest } = data;
    const many = pickOne(tr("Rounds"), [1, 2, 3, 4, 6, 8].map(n => [n, n === 1 ? tr("One, without breaks") : tr("{0} rounds, breaks of {1} min", n, rest)]), v => { rounds = Number(v); });
    many.value = rounds;
    const roundRow = el("div", { className: "right" }, el("span", { className: "words" }, el("span", { textContent: tr("Rounds") }), el("small", { textContent: tr("Work and rest by turns, as in Pomodoro") })), many);
    const calmRows = sounds(data.sound);
    const start = () => { unlockSound(); send("focus", { turn, goal: goal.value, minutes, stay: stay.ariaChecked === "true", hush: hush.ariaChecked === "true", plain: plain.ariaChecked === "true", rounds }); };
    goal.onkeydown = own.onkeydown = e => { if (e.key === "Enter") { e.preventDefault(); start(); } };
    const group = el("div", { className: "segments times" }, ...times, own);
    group.role = "group"; group.ariaLabel = tr("Minutes");
    return [el("div", { className: "focuscard" }, head(tr("Focus on this tab")), goal, el("div", { className: "title", textContent: tr("Minutes") }), group, roundRow, stayRow, hushRow, plainRow, ...calmRows, ...(data.closed ? [el("p", { textContent: data.closed === 1 ? tr("One site is closed meanwhile.") : tr("{0} sites are closed meanwhile.", data.closed) })] : []),
      el("p", { textContent: tr("Other tabs are hidden and links that open new ones wait until you are done.") }), el("div", { className: "actions" }, page, el("button", { className: "primary", textContent: tr("Start"), onclick: start })))];
  },
  question({ text, yes }) {
    root.role = "alertdialog";
    // A second, hurried click must not answer.
    const accept = el("button", { className: "primary", textContent: yes, onclick: () => { if (performance.now() - openedAt > 400) choose(1); } });
    const cancel = el("button", { textContent: tr("Cancel"), className: "cancel", onclick: () => choose(0) });
    return [el("div", { className: "question" }, el("p", { textContent: text }), el("div", { className: "actions" }, cancel, accept))];
  },
};

// Calm sounds are made here from noise, so that nothing has to be fetched. They play on while the menu is closed.
let sound = null, sounding = 0;
const unlockSound = () => { sound ??= { context: new AudioContext() }; sound.context.resume(); return sound; };
function calmSound(kind) {
  if (kind === sounding) return;
  sounding = kind;
  if (sound?.gain) { const { gain, source, context } = sound; gain.gain.setTargetAtTime(0, context.currentTime, .3); setTimeout(() => source.stop(), 1500); sound.gain = null; if (!kind) setTimeout(() => { if (!sounding) context.suspend(); }, 1600); }
  if (!kind) return;
  const { context } = unlockSound(), length = context.sampleRate * 8, buffer = context.createBuffer(2, length, context.sampleRate);
  for (let c = 0; c < 2; c++) {
    const data = buffer.getChannelData(c), fade = context.sampleRate / 2;
    for (let i = 0, last = 0; i < length; i++) { last = (last + .02 * (Math.random() * 2 - 1)) / 1.02; data[i] = kind === 1 ? (Math.random() * 2 - 1) * .5 + last : last * 3.5; }
    // The end runs into the beginning, so that the loop is not heard.
    for (let i = 0; i < fade; i++) { const at = i / fade; data[i] = data[i] * at + data[length - fade + i] * (1 - at); }
  }
  const source = Object.assign(context.createBufferSource(), { buffer, loop: true, loopEnd: 7.5 }), filter = Object.assign(context.createBiquadFilter(), { type: "lowpass" }), gain = context.createGain();
  filter.frequency.value = { 1: 2600, 2: 700, 3: 320 }[kind];
  gain.gain.value = 0;
  gain.gain.setTargetAtTime({ 1: .07, 2: .16, 3: .2 }[kind], context.currentTime, .8);
  source.connect(filter).connect(gain).connect(context.destination);
  if (kind === 2) { const wave = context.createOscillator(), depth = context.createGain(); wave.frequency.value = .09; depth.gain.value = 420; wave.connect(depth).connect(filter.frequency); wave.start(); source.onended = () => wave.stop(); }
  source.start();
  Object.assign(sound, { source, gain });
}

function measure() {
  if (!root.firstChild) return;
  root.style.maxHeight = `${space[1] / devicePixelRatio}px`;
  root.style.maxWidth = `${space[0] / devicePixelRatio}px`;
  root.classList.toggle("low", space[1] / devicePixelRatio < 820);
  const { width, height } = root.getBoundingClientRect(), px = n => Math.round(n * devicePixelRatio);
  // Only the columns themselves are part of the window; the page shows between and beside them.
  const shape = [...root.querySelectorAll(":scope > .pane")].map(p => { const r = p.getBoundingClientRect(); return [px(r.left), px(r.top), px(r.right), px(r.bottom)]; });
  send("size", { turn, width: Math.ceil(width * devicePixelRatio), height: Math.ceil(height * devicePixelRatio), shape });
}

const fileRows = new Map();
let fileList = null, openedByItself = false, fileTimer = 0;
function fillFiles(files) {
  const shown = files.slice(0, 5), before = fileList.childElementCount;
  for (const id of fileRows.keys()) if (!shown.some(f => f.id === id)) { fileRows.get(id).node.remove(); fileRows.delete(id); }
  shown.forEach((f, i) => {
    if (!fileRows.has(f.id)) fileRows.set(f.id, fileRow(f.id));
    const { node, show } = fileRows.get(f.id);
    show(f);
    if (fileList.children[i] !== node) fileList.insertBefore(node, fileList.children[i] ?? null);
  });
  if (!shown.length) fileList.replaceChildren(nothing("\uE896", tr("No downloads yet")));
  else fileList.querySelector(":scope > .nothing")?.remove();
  // What came by itself goes by itself, unless it asks something or the mouse is on it.
  clearTimeout(fileTimer);
  if (openedByItself && !files.some(f => f.review || f.asks)) fileTimer = setTimeout(function gone() { if (root.matches(":hover")) fileTimer = setTimeout(gone, 1500); else send("file", { turn, id: 0, act: "over" }); }, 5000);
  return before !== fileList.childElementCount;
}
function fileRow(id) {
  const type = el("span", { className: "type icon", ariaHidden: "true" }), name = el("span", { className: "name", dir: "auto" }), about = el("span", { className: "far" }), bar = el("i", { className: "line" }), does = el("div", { className: "does" });
  const act = what => () => send("file", { turn, id, act: what }), open = el("button", { className: "file-open", onclick: act("open") }, type, el("span", { className: "words" }, name, about));
  const node = el("section", { className: "download" }, open, does, bar);
  const button = (glyph, label, what) => { const b = el("button", { className: "icon", textContent: glyph, title: label, onclick: act(what) }); b.ariaLabel = label; return b; };
  let was = "";
  return { node, show(f) {
    const [glyph, color] = fileKind(f.name);
    type.textContent = f.review || f.asks ? "\uE7BA" : glyph;
    node.dataset.color = f.review || f.asks ? "yellow" : color;
    name.textContent = f.name;
    open.title = f.done && !f.missing ? tr("Open {0}", f.name) : f.name;
    about.textContent = fileAbout(f);
    bar.hidden = !f.active || f.review || f.asks;
    bar.classList.toggle("unsure", !(f.total > 0));
    bar.style.setProperty("--far", f.total > 0 ? f.received / f.total : 1);
    node.classList.toggle("paused", f.paused);
    node.classList.toggle("bad", !f.active && !f.done);
    open.disabled = !f.done || f.missing;
    const key = [f.active, f.paused, f.done, f.review, f.asks, f.missing].join();
    if (key === was) return;
    was = key;
    does.replaceChildren(...(f.review ? [el("button", { className: "word", textContent: tr("Discard"), onclick: act("discard") }), el("button", { className: "word primary", textContent: tr("Keep"), onclick: act("keep") })]
      : f.asks ? [button("\uE711", tr("Cancel"), "cancel"), el("button", { className: "word primary", textContent: tr("Answer"), onclick: act("answer") })]
      : f.active ? [button(f.paused ? "\uE768" : "\uE769", f.paused ? tr("Continue") : tr("Pause"), "pause"), button("\uE711", tr("Cancel"), "cancel")]
      : [...(f.done && !f.missing ? [button("\uE838", tr("Show in folder"), "show")] : []), button("\uE711", tr("Remove from this list. The file stays."), "remove")]));
  } };
}
chrome.webview.addEventListener("message", ({ data }) => {
  if (data.type === "files_now") { if (shownType === "files" && fileList?.isConnected) { fillFiles(data.files); measure(); } return; }
  if (data.type === "calm") return calmSound(data.sound);
  clearTimeout(fileTimer);
  if (data.type === "clear") { sitePage = ""; clearTimeout(flyTimer); fly = flyFrom = null; flyLabel = ""; root.className = ""; return root.replaceChildren(); }
  if (data.type === "mark") return root.querySelectorAll(".row").forEach((r, i) => r.classList.toggle("marked", i === data.index));
  const again = root.firstChild && turn && data.type === shownType ? [...root.querySelectorAll("button")].indexOf(document.activeElement) : -1;
  shownType = data.type;
  ({ turn, space } = data);
  openedAt = performance.now();
  paint(data);
  hints = data.hints ?? {};
  root.style.width = "";
  root.className = "";
  const opened = data.type === "main" && flyLabel, scrolled = root.querySelector(".main .scroll")?.scrollTop ?? 0;
  fly = flyFrom = null;
  flyLabel = "";
  root.replaceChildren(...shows[data.type](data));
  root.scrollTop = 0;
  if (opened) {
    root.style.maxHeight = `${space[1] / devicePixelRatio}px`;
    root.querySelector(".main .scroll").scrollTop = scrolled;
    [...root.querySelectorAll(".main [aria-haspopup]")].find(b => b.textContent.includes(opened))?.click();
  }
  // Zooming redraws the menu, and the keyboard stays where it was.
  (root.querySelectorAll("button")[again] ?? root.querySelector("input, .cancel") ?? root).focus();
  if (data.type === "form") root.querySelector("input").select();
  measure();
  // The window shows only now, complete at once. The page needs a frame to draw it, and the engine one more to hand it to Windows.
  const drawn = turn;
  requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => send("drawn", { turn: drawn }))));
});
addEventListener("resize", measure); // also when the popup moves to a screen with different scaling
addEventListener("keydown", e => {
  if (root.querySelector("select:open")) return; // its keys are its own
  if (fly && (e.key === "Escape" || (e.key === "ArrowLeft" || e.key === "ArrowRight") && fly.contains(document.activeElement) && !document.activeElement.closest(".pair"))) { e.preventDefault(); return closeFly(true); }
  if (e.key === "Escape" || (e.key === "Tab" && root.role === "menu")) { e.preventDefault(); return send("close"); }
  if (root.role !== "menu") return;
  const here = document.activeElement;
  if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && here.ariaHasPopup) { e.preventDefault(); return here.click(); }
  const pane = here.closest(".pane") ?? root.querySelector(".main") ?? root;
  const items = [...pane.querySelectorAll("button:enabled")], at = items.indexOf(document.activeElement);
  const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: WAY, ArrowLeft: -WAY }[e.key];
  if (step) { e.preventDefault(); items[at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length]?.focus(); }
  if (e.key === "Home" || e.key === "End") { e.preventDefault(); items.at(e.key === "Home" ? 0 : -1)?.focus(); }
  const latin = e.keyCode >= 65 && e.keyCode <= 90 ? String.fromCharCode(e.keyCode) : null;
  if ((latin || /^\p{L}$/u.test(e.key)) && !e.ctrlKey && !e.altKey) {
    const from = [...items.slice(at + 1), ...items.slice(0, at + 1)];
    const named = letter => letter.length === 1 && from.find(i => (i.querySelector("span:not(.icon):not(.person)")?.textContent ?? "").toLowerCase().startsWith(letter.toLowerCase()));
    // With an Arabic keyboard, the key's Latin letter finds the line.
    (named(e.key) || latin && named(latin))?.focus?.();
  }
});
addEventListener("contextmenu", e => e.preventDefault());
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => e.preventDefault());
send("ready");
