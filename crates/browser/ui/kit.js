"use strict";
// The parts of kit.css, for the window, its menus and its notices. Texts from websites are only ever inserted as text.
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
  // The same on a computer that draws slowly, and in half the time.
  const { classList } = document.documentElement, light = classList.contains("light-work");
  if (light) duration = classList.contains("bare-work") ? 0 : Math.min(duration, 90);
  if (calm.matches || light) frames = frames.map(({ transform, translate, scale, ...rest }) => rest);
  if (!frames.some(f => Object.keys(f).length)) return null;
  globalThis.watchPace?.();
  return node.animate(frames, { duration, easing: "cubic-bezier(.23, 1, .32, 1)" });
};

/** What a list says while there is nothing in it: always with the same air around it. */
const nothing = (glyph, text, more) => el("div", { className: "nothing" }, el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("p", { textContent: text }), ...(more ? [el("small", { textContent: more })] : []));

/** A switch on a page. */
const toggle = (label, on, onchange) => el("input", { type: "checkbox", className: "switch", role: "switch", ariaLabel: label, checked: on, onchange });
/** A switch in a menu, where it is a button among others. */
const flipOf = (label, on, onclick) => el("button", { type: "button", className: "flip", role: "switch", ariaLabel: label, ariaChecked: String(on), onclick });
/** A tick and its words: the box itself, and the line to show. */
const tick = (label, props = {}) => { const box = el("input", { type: "checkbox", ...props }); return [box, el("label", { className: "choice" }, box, label)]; };
/** A list of which one is chosen. `items` are pairs of a value and its words. */
const pickOne = (label, items, onchange, props = {}) => el("select", { className: "box", ariaLabel: label, onchange: e => onchange(e.target.value), ...props }, ...items.map(([value, text]) => el("option", { value: String(value), textContent: text })));
/** A row of choices of which one holds. `mark` shows which, and `choose` hears of a new one. */
function segmented(label, items, choose, name = "") {
  const node = el("div", { className: `segments ${name}`.trim(), role: "group", ariaLabel: label }, ...items.map(([value, text]) => { const b = button(text, () => choose(value)); b.dataset.value = value; return b; }));
  node.mark = value => { for (const b of node.children) if (b.dataset.value !== undefined) b.ariaPressed = String(b.dataset.value === String(value)); return node; };
  return node;
}

const toHex = (h, s, v) => "#" + [5, 3, 1].map(n => { const k = (n + h / 60) % 6; return Math.round(255 * (v - v * s * Math.max(0, Math.min(k, 4 - k, 1)))).toString(16).padStart(2, "0"); }).join("");
const fromHex = hex => {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255), v = Math.max(r, g, b), c = v - Math.min(r, g, b);
  return [c ? 60 * ((v === r ? (g - b) / c : v === g ? 2 + (b - r) / c : 4 + (r - g) / c) + 6) % 360 : 0, v ? c / v : 0, v];
};
/** A field, a slider and a box to find any color. Windows' own one would close the menu that it is opened from. */
function colorField(hex, choose) {
  let [h, s, v] = fromHex(hex), timer = 0;
  const knob = el("i"), plane = el("div", { className: "plane", role: "slider", tabIndex: 0, ariaLabel: tr("Strength and brightness") }, knob);
  const hue = el("input", { type: "range", className: "hue", min: 0, max: 359, ariaLabel: tr("Shade") }), box = el("input", { className: "box code", dir: "ltr", maxLength: 7, spellcheck: false, autocomplete: "off", ariaLabel: tr("Code of the color") });
  const draw = () => {
    const now = toHex(h, s, v);
    plane.style.setProperty("--hue", `hsl(${h} 100% 50%)`);
    knob.style.cssText = `left:${s * 100}%;top:${(1 - v) * 100}%;background:${now}`;
    plane.ariaValueText = now;
    hue.value = h;
    if (document.activeElement !== box) box.value = now;
    return now;
  };
  // While the mouse moves, a few times a second are enough.
  const tell = () => { draw(); timer ||= setTimeout(() => { timer = 0; choose(toHex(h, s, v)); }, 90); };
  const within = n => Math.min(1, Math.max(0, n));
  const aim = e => { const r = plane.getBoundingClientRect(); s = within((e.clientX - r.left) / r.width); v = 1 - within((e.clientY - r.top) / r.height); tell(); };
  plane.onpointerdown = e => { if (e.button) return; plane.setPointerCapture(e.pointerId); aim(e); };
  plane.onpointermove = e => { if (plane.hasPointerCapture(e.pointerId)) aim(e); };
  plane.onkeydown = e => { const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key]; if (!way) return; e.preventDefault(); e.stopPropagation(); s = within(s + way[0] * .02); v = within(v + way[1] * .02); tell(); };
  hue.oninput = () => { h = Number(hue.value); tell(); };
  box.oninput = () => { const found = /^#?([\da-f]{6})$/i.exec(box.value.trim()); if (found) { [h, s, v] = fromHex("#" + found[1]); tell(); } };
  box.onblur = draw;
  draw();
  return el("div", { className: "any-color" }, plane, hue, box);
}
/** A row of colors to choose from. The last one opens the field for any other. `grown` hears when the row takes more room or less. */
function colorDots(names, now, choose, grown = () => {}) {
  const own = () => /^#[\da-f]{6}$/i.test(now ?? ""), more = el("button", { type: "button", className: "any", title: tr("Any color"), ariaLabel: tr("Any color"), ariaExpanded: "false" });
  const all = names.map(c => { const b = el("button", { type: "button", title: tr(c), ariaLabel: tr("Color {0~}", c), onclick: () => { now = c; mark(); choose(c); } }); b.dataset.color = c; return b; });
  const node = el("div", { className: "colors" }, el("div", { className: "dots" }, ...all, more));
  function mark() { for (const b of all) b.ariaPressed = String(b.dataset.color === now); more.ariaPressed = String(own()); if (own()) more.dataset.color = now; else delete more.dataset.color; }
  more.onclick = () => {
    const open = node.querySelector(".any-color");
    if (open) open.remove();
    else {
      const from = own() ? now : getComputedStyle(all.find(b => b.dataset.color === now) ?? all[1]).getPropertyValue("--c").trim();
      node.append(colorField(/^#[\da-f]{6}$/i.test(from) ? from : "#2f6fd0", c => { now = c; mark(); choose(c); }));
      node.querySelector(".plane").focus();
    }
    more.ariaExpanded = String(!open);
    grown();
  };
  mark();
  return node;
}
