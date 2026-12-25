"use strict";
// Shared by the window and its popup: puts the chosen colours, shapes and letters on the page.
const FONTS = {
  system: ["Windows", '"Segoe UI Variable Text", "Segoe UI", sans-serif'], rounded: ["Friendly", '"Trebuchet MS", "Segoe UI", sans-serif'],
  classic: ["Classic", 'Tahoma, Verdana, sans-serif'], book: ["Book", '"Sitka Text", Georgia, serif'], mono: ["Typewriter", '"Cascadia Mono", Consolas, monospace'],
};
function paint({ dark, private: secret, colors, corners, font }) {
  const root = document.documentElement;
  root.classList.toggle("dark", dark);
  root.classList.toggle("private-window", secret);
  for (const [name, color] of Object.entries(colors)) root.style.setProperty(`--${name}`, color);
  root.style.setProperty("--r", `${corners}px`);
  root.style.setProperty("--font", (FONTS[font] ?? FONTS.system)[1]);
}
