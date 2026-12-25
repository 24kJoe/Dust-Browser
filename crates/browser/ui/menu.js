"use strict";
// The popup. Titles and addresses come from websites, so they are only ever inserted as text.
const root = document.getElementById("root");
const send = (cmd, data = {}) => chrome.webview.postMessage({ cmd, ...data });
const el = (tag, props = {}, ...children) => { const node = Object.assign(document.createElement(tag), props); node.append(...children); return node; };

// Names on the left are ours, or the engine's for a page's own menu.
const glyphs = {
  add: "\uE710", window: "\uE78B", private: "\uE727", focus: "\uE7B3", search: "\uE721", favorite: "\uE734", favorite_on: "\uE735", favorites: "\uE728",
  history: "\uE81C", downloads: "\uE896", reader: "\uE736", find: "\uE773", print: "\uE749", save: "\uE74E", settings: "\uE713", keyboard: "\uE765",
  fullscreen: "\uE740", zoom: "\uE71E", reload: "\uE72C", duplicate: "\uE7C4", pin: "\uE718", unpin: "\uE77A", mute: "\uE74F", unmute: "\uE767",
  code: "\uE943", inspectElement: "\uE943", dockRight: "\uE90D", dockBottom: "\uE90E", media: "\uEC4F", extension: "\uEA86", paint: "\uE790", person: "\uE77B", key: "\uE8D7", group: "\uE8EC", ungroup: "\uE8A7", fold: "\uE70E", unfold: "\uE70D", remove: "\uE74D",
  close: "\uE711", undo: "\uE7A7", tab: "\uE737", globe: "\uE774",
  back: "\uE72B", forward: "\uE72A", saveAs: "\uE74E", copy: "\uE8C8", cut: "\uE8C6", paste: "\uE77F", pasteAndMatchStyle: "\uE77F", redo: "\uE7A6",
  selectAll: "\uE8B3", openLinkInNewWindow: "\uE8A7", copyLinkLocation: "\uE71B", saveLinkAs: "\uE74E", saveImageAs: "\uE74E", copyImage: "\uE8B9",
  copyImageLocation: "\uE71B", saveMediaAs: "\uE74E", copyVideoFrame: "\uE8B9", loop: "\uE8EE",
};
const icon = name => el("span", { className: "icon", ariaHidden: "true", textContent: glyphs[name] ?? "" });

let shownType = "", turn = 0, space = [1600, 900], openedAt = 0;
const choose = id => send("choose", { turn, id });

const person = ([name, color]) => { const node = el("span", { className: "person", textContent: [...name][0]?.toUpperCase() ?? "?" }); node.dataset.color = color; return node; };
const pinButton = (pin, label) => {
  const node = el("button", { className: "icon pin", title: pin.on ? "Unpin from toolbar" : "Pin to toolbar", onclick: () => choose(pin.id), textContent: pin.on ? "\uE841" : "\uE718" });
  node.ariaLabel = `${node.title}: ${label}`;
  node.ariaPressed = String(pin.on);
  return node;
};
const line = ({ id, icon: name, label, keys, disabled, checked, face, image, pin }) => {
  if (pin && pin.id !== id) {
    // Two buttons in one row: the thing itself, and its pin.
    return el("div", { className: "pair" }, line({ id, icon: name, label, keys, disabled, image }), pinButton(pin, label));
  }
  const node = el("button", { className: "item", disabled: !!disabled, onclick: () => choose(id) }, face ? person(face) : image ? el("span", { className: "icon" }, el("img", { src: image, alt: "" })) : icon(checked ? "" : name), el("span", { textContent: label }), el("kbd", { textContent: keys ?? "" }));
  node.role = "menuitem";
  if (checked) node.firstChild.textContent = "\uE73E";
  if (pin) { node.lastChild.className = "icon"; node.lastChild.textContent = pin.on ? "\uE841" : "\uE718"; node.ariaLabel = label; node.role = "menuitemcheckbox"; node.ariaChecked = String(pin.on); }
  return node;
};
const big = ({ id, icon: name, label, keys }) => {
  const node = el("button", { title: keys ? `${label} (${keys})` : label, onclick: () => choose(id) }, icon(name), el("span", { textContent: label }));
  node.role = "menuitem";
  return node;
};
const picture = ({ image, icon: name }) => el("span", { className: "pic" }, image ? el("img", { src: image, alt: "" }) : icon(name));

const shows = {
  menu({ top = [], groups, zoom, bottom = [], head, head_pin, title }) {
    root.role = "menu";
    const parts = groups.map(items => el("div", { className: "group" }, ...items.map(line)));
    if (head) parts.unshift(el("div", { className: "head" }, person(head), el("span", { textContent: head[0] }), ...(head_pin ? [pinButton(head_pin, "Profile")] : [])));
    if (title) parts.unshift(el("div", { className: "title", textContent: title }));
    if (top.length) parts.unshift(el("div", { className: "top" }, ...top.map(big)));
    if (zoom) {
      const step = (id, text, label) => el("button", { className: text.length > 1 ? "" : "icon", textContent: text, title: label, ariaLabel: label, onclick: () => choose(id) });
      parts.push(el("div", { className: "zoom" }, icon("zoom"), el("span", { className: "name", textContent: "Zoom" }),
        step(7, "\uE738", "Zoom out (Ctrl+Minus)"), step(8, zoom, "Actual size (Ctrl+0)"), step(6, "\uE710", "Zoom in (Ctrl+Plus)")));
    }
    if (bottom.length) parts.push(el("div", { className: "bottom" }, ...bottom.map(big)));
    return parts;
  },
  extensions({ rows, all }) {
    root.role = "dialog";
    const flip = (id, on, label) => { const node = el("button", { className: "flip", onclick: () => choose(id) }); node.role = "switch"; node.ariaChecked = String(on); node.ariaLabel = label; return node; };
    const close = el("button", { className: "icon", textContent: "\uE711", title: "Close", ariaLabel: "Close", onclick: () => send("close") });
    const list = rows.map(r => {
      const open = el("button", { className: "open", title: r.opens ? `Open ${r.name}` : r.name, onclick: () => choose(r.opens ? r.id : 2) }, el("span", { className: "icon" }, r.image ? el("img", { src: r.image, alt: "" }) : glyphs.extension), el("span", { className: "name", textContent: r.name }), el("small", { textContent: r.on ? r.reach : "Off" }));
      return el("div", { className: `extension${r.on ? "" : " off"}` }, open, flip(r.switch, r.on, `${r.name} is on`), pinButton(r.pin, r.name));
    });
    const foot = [["Discover more extensions", "globe", 1], ["Manage extensions", "settings", 2]].map(([label, icon, id]) => line({ id, icon, label }));
    foot.forEach(node => node.removeAttribute("role"));
    return [el("div", { className: "extensions" }, el("div", { className: "head" }, el("h2", { textContent: "Extensions" }), close),
      ...(rows.length ? [el("div", { className: "allow" }, el("b", { textContent: "Allow extensions" }), flip(all, rows.some(r => r.on), "Allow extensions")), el("div", { className: "sheet" }, ...list)] : [el("p", { textContent: "No extensions yet. They can block ads, check your spelling and more." })]),
      el("div", { className: "group" }, ...foot))];
  },
  form({ label, name, color, palette = [], groups }) {
    root.role = "dialog";
    const box = el("input", { className: "box", value: name, placeholder: label, ariaLabel: label, maxLength: 200, autocomplete: "off", spellcheck: false });
    const edit = () => send("edit", { turn, name: box.value, color: color ?? "" });
    box.oninput = edit;
    box.onkeydown = e => { if (e.key === "Enter") send("close"); };
    const dots = palette.map(c => {
      const dot = el("button", { title: c, ariaLabel: `Color ${c}`, onclick: () => { color = c; dots.forEach(d => { d.ariaPressed = String(d === dot); }); edit(); } });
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
      const node = el("div", { className: `row${i ? "" : " marked"}` }, picture(r), el("span", { textContent: r.title }), el("span", { className: "detail", textContent: r.detail }));
      if (r.tab) node.append(el("span", { className: "chip", textContent: "Switch to tab" }));
      node.role = "option";
      // On press, before the address bar can lose the keyboard.
      node.onpointerdown = e => { if (e.button === 0) { e.preventDefault(); choose(r.id); } };
      return node;
    });
  },
  tabs({ tabs }) {
    root.role = "dialog";
    const box = el("input", { className: "box", placeholder: "Search tabs", ariaLabel: "Search tabs", autocomplete: "off", spellcheck: false });
    const list = el("div");
    let marked = 0;
    const mark = by => {
      const rows = [...list.querySelectorAll(".row")];
      marked = rows.length ? (marked + by + rows.length) % rows.length : 0;
      rows.forEach((r, i) => r.classList.toggle("marked", i === marked));
      rows[marked]?.scrollIntoView({ block: "nearest" });
    };
    const fill = () => {
      const words = box.value.toLowerCase().split(/\s+/).filter(Boolean);
      const found = tabs.filter(t => words.every(w => `${t.title} ${t.detail ?? ""}`.toLowerCase().includes(w)));
      list.replaceChildren(...found.map(t => {
        const node = el("button", { className: "row", tabIndex: -1, onclick: () => choose(t.id) }, picture({ image: t.image, icon: "globe" }), el("span", { textContent: t.title }), el("span", { className: "detail", textContent: t.detail ?? "" }));
        if (t.active) node.append(el("span", { className: "chip", textContent: "This tab" }));
        return node;
      }));
      if (!found.length) list.append(el("p", { textContent: "No tab matches." }));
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
  question({ text, yes }) {
    root.role = "alertdialog";
    // A second, hurried click must not answer.
    const accept = el("button", { className: "primary", textContent: yes, onclick: () => { if (performance.now() - openedAt > 400) choose(1); } });
    const cancel = el("button", { textContent: "Cancel", className: "cancel", onclick: () => choose(0) });
    return [el("div", { className: "question" }, el("p", { textContent: text }), el("div", { className: "actions" }, cancel, accept))];
  },
};

function measure() {
  if (!root.firstChild) return;
  root.style.maxHeight = `${space[1] / devicePixelRatio}px`;
  root.style.maxWidth = `${space[0] / devicePixelRatio}px`;
  const { width, height } = root.getBoundingClientRect();
  send("size", { turn, width: Math.ceil(width * devicePixelRatio), height: Math.ceil(height * devicePixelRatio) });
}

chrome.webview.addEventListener("message", ({ data }) => {
  if (data.type === "clear") return root.replaceChildren();
  if (data.type === "mark") return root.querySelectorAll(".row").forEach((r, i) => r.classList.toggle("marked", i === data.index));
  const again = root.firstChild && turn && data.type === shownType ? [...root.querySelectorAll("button")].indexOf(document.activeElement) : -1;
  shownType = data.type;
  ({ turn, space } = data);
  openedAt = performance.now();
  paint(data);
  root.style.width = "";
  root.replaceChildren(...shows[data.type](data));
  root.scrollTop = 0;
  // Zooming redraws the menu, and the keyboard stays where it was.
  (root.querySelectorAll("button")[again] ?? root.querySelector("input, .cancel") ?? root).focus();
  if (data.type === "form") root.querySelector("input").select();
  measure();
});
addEventListener("resize", measure); // also when the popup moves to a screen with different scaling
addEventListener("keydown", e => {
  if (e.key === "Escape" || (e.key === "Tab" && root.role === "menu")) { e.preventDefault(); return send("close"); }
  if (root.role !== "menu") return;
  const items = [...root.querySelectorAll("button:enabled")], at = items.indexOf(document.activeElement);
  const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 1, ArrowLeft: -1 }[e.key];
  if (step) { e.preventDefault(); items[at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length]?.focus(); }
  if (e.key === "Home" || e.key === "End") { e.preventDefault(); items.at(e.key === "Home" ? 0 : -1)?.focus(); }
  if (/^\p{L}$/u.test(e.key) && !e.ctrlKey && !e.altKey) {
    const from = [...items.slice(at + 1), ...items.slice(0, at + 1)];
    from.find(i => (i.querySelector("span:not(.icon)")?.textContent ?? "").toLowerCase().startsWith(e.key.toLowerCase()))?.focus();
  }
});
addEventListener("contextmenu", e => e.preventDefault());
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => e.preventDefault());
send("ready");
