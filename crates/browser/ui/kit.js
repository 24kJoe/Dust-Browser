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
