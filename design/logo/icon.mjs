// Makes every icon of Dust with Edge: dust.svg, the icon of the program, the sign on Dust's own pages, and the icons of the website.
// Usage: node design/logo/icon.mjs
import { spawn } from "node:child_process";
import fs from "node:fs";
import { createServer } from "node:http";
import os from "node:os";
import path from "node:path";
const here = import.meta.dirname, root = path.join(here, "../.."), site = path.join(root, "dust-browser-web/public");
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
// The D and its ring, traced from dust.webp. The D is in two parts, above and below the ring that crosses it.
const at = (scale, text) => text.replace(/(-?[\d.]+)[ ,](-?[\d.]+)/g, (_, x, y) => [x - 703, y - 466].map(v => +(256 + v * scale).toFixed(1)).join(" "));
const upper = "M287 38L620 38C895 38 1143 170 1168 400L1055 462L1055 440C1000 350 890 285 755 285C590 285 430 362 287 478Z";
const lower = "M1168 395C1188 680 990 894 690 894L287 894L287 795C500 740 850 610 1168 395Z";
const ring = "M287 478C150 570 42 690 42 775C42 815 85 834 150 834C395 834 830 632 1110 453C1270 335 1365 260 1365 190C1365 140 1320 114 1215 114C1140 114 1060 130 1010 146C1060 136 1130 124 1200 124C1280 124 1317 150 1317 195C1317 265 1230 335 1110 414C800 600 430 800 175 800C115 800 90 775 90 742C90 670 170 585 287 490Z";
const stops = list => list.map(([o, v, a]) => `<stop offset="${o}" stop-color="rgb(${v},${v},${v})"${a === undefined ? "" : ` stop-opacity="${a}"`}/>`).join("");
const line = (id, from, to, list) => { const [[x1, y1], [x2, y2]] = [from, to]; return `<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}">${stops(list)}</linearGradient>`; };
/** The whole icon. In small sizes the mark is bigger, its ring thicker and its shadows lighter, so it stays clear. An iPhone rounds the corners itself. */
function drawing({ small = false, round = true } = {}) {
  const scale = small ? .335 : .272, p = (x, y) => at(scale, `${x} ${y}`).split(" "), dark = v => small ? Math.round(70 + v * .74) : v;
  const shades = list => list.map(([o, v]) => [o, dark(v)]);
  // Fine sand on the D, as in the picture. Small sizes would only look dirty.
  const sand = small ? "" : `<filter id="sand" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency=".8" numOctaves="2" seed="4"/><feColorMatrix values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  .5 0 0 0 -.21"/><feComposite in2="SourceAlpha" operator="in" result="s"/><feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="s"/></feMerge></filter>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">${stops([[0, 24], [1, 5]])}</linearGradient>${
    line("u", p(280, 190), p(850, 830), shades([[0, 236], [.2, 205], [.4, 148], [.56, 92], [.75, 44], [1, 18]]))}${line("l", p(0, 480), p(0, 894), shades([[0, 28], [.27, 68], [.5, 115], [.75, 165], [1, 205]]))}${
    line("s", p(287, 0), p(850, 0), [[0, 0, small ? .6 : .88], [.2, 0, small ? .45 : .7], [.42, 0, small ? .25 : .42], [.7, 0, .12], [1, 0, 0]])}${line("r", p(42, 800), p(1365, 130), small ? [[0, 255], [1, 255]] : [[0, 240], [.55, 212], [1, 240]])}${sand}</defs>`
    + `<rect width="512" height="512"${round ? ' rx="126"' : ""} fill="url(#bg)"/>${round ? `<rect x="${small ? 8 : 3}" y="${small ? 8 : 3}" width="${small ? 496 : 506}" height="${small ? 496 : 506}" rx="${small ? 118 : 123}" fill="none" stroke="#fff" stroke-opacity=".2" stroke-width="${small ? 16 : 6}"/>` : ""}`
    + `<g${small ? "" : ' filter="url(#sand)"'}><path d="${at(scale, upper)}" fill="url(#u)"/><path d="${at(scale, lower)}" fill="url(#l)"/></g><path d="${at(scale, lower)}" fill="url(#s)"/>`
    + `<path d="${at(scale, ring)}" fill="url(#r)"${small ? ' stroke="#fff" stroke-width="13" stroke-linejoin="round"' : ""}/></svg>`;
}
const work = fs.mkdtempSync(path.join(os.tmpdir(), "dust-icon-"));
const page = `<!doctype html><meta charset="utf-8"><body><script>
const load = async src => { const i = new Image; i.src = src; await i.decode(); return i; };
const drawn = (picture, size) => { const c = document.createElement("canvas"); c.width = c.height = size; const x = c.getContext("2d"); x.imageSmoothingQuality = "high"; x.drawImage(picture, 0, 0, size, size); return c; };
const vector = text => load("data:image/svg+xml," + encodeURIComponent(text));
(async () => {
  const svg = ${JSON.stringify(drawing())}, big = await vector(svg), square = await vector(${JSON.stringify(drawing({ round: false }))}), little = await vector(${JSON.stringify(drawing({ small: true }))});
  const raw = c => { const b = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let s = ""; for (const v of b) s += String.fromCharCode(v); return btoa(s); };
  const png = (picture, size) => drawn(picture, size).toDataURL("image/png").split(",")[1];
  await fetch("/done", { method: "POST", body: JSON.stringify({ svg, raw: ${JSON.stringify(sizes)}.filter(s => s < 256).map(s => raw(drawn(s <= 48 ? little : big, s))), whole: png(big, 256), sign: png(little, 64), i192: png(big, 192), i512: png(big, 512), apple: png(square, 180) }) });
})().catch(e => fetch("/done", { method: "POST", body: JSON.stringify({ problem: String(e) }) }));
</script>`;
// The page says itself when it is done. Pictures take a moment, and Edge would not wait for them.
let edge;
const drawn = await new Promise((ok, no) => {
  const server = createServer((q, r) => {
    if (q.method !== "POST") { r.writeHead(200, { "Content-Type": "text/html" }); return r.end(page); }
    let body = "";
    q.setEncoding("utf8").on("data", d => { body += d; }).on("end", () => { r.end(); server.close(); server.closeAllConnections(); const all = JSON.parse(body); if (all.problem) no(new Error(all.problem)); else ok(all); });
  }).listen(0, "127.0.0.1", () => {
    edge = spawn("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${path.join(work, "profile")}`, `http://127.0.0.1:${server.address().port}/`], { stdio: "ignore" });
  });
  setTimeout(() => no(new Error("Edge did not draw the pictures.")), 40000).unref();
}).finally(() => edge?.kill());
const bytes = text => Buffer.from(text, "base64");
/** An icon file with these sizes. Only the largest is compressed: older programs cannot read compressed small ones. */
function icon(wanted) {
  const pictures = wanted.map(s => {
    if (s === 256) return bytes(drawn.whole);
    const raw = bytes(drawn.raw[sizes.indexOf(s)]), info = Buffer.alloc(40);
    for (let i = 0; i < raw.length; i += 4) [raw[i], raw[i + 2]] = [raw[i + 2], raw[i]]; // blue comes first
    info.writeUInt32LE(40, 0); info.writeInt32LE(s, 4); info.writeInt32LE(s * 2, 8); info.writeUInt16LE(1, 12); info.writeUInt16LE(32, 14);
    const rows = Array.from({ length: s }, (_, y) => raw.subarray((s - 1 - y) * s * 4, (s - y) * s * 4)); // stored from the bottom up
    return Buffer.concat([info, ...rows, Buffer.alloc(Math.ceil(s / 32) * 4 * s)]); // and an empty mask
  });
  const head = Buffer.alloc(6 + 16 * wanted.length);
  head.writeUInt16LE(1, 2); head.writeUInt16LE(wanted.length, 4);
  let at = head.length;
  wanted.forEach((s, i) => {
    const o = 6 + 16 * i;
    head[o] = head[o + 1] = s % 256; head.writeUInt16LE(1, o + 4); head.writeUInt16LE(32, o + 6);
    head.writeUInt32LE(pictures[i].length, o + 8); head.writeUInt32LE(at, o + 12); at += pictures[i].length;
  });
  return Buffer.concat([head, ...pictures]);
}
fs.writeFileSync(path.join(here, "dust.svg"), drawn.svg);
fs.writeFileSync(path.join(root, "crates/browser/assets/dust.ico"), icon(sizes));
const settings = path.join(root, "crates/browser/ui/settings.js"), text = fs.readFileSync(settings, "utf8"), sign = /const LOGO = "[^"]*";/;
if (!sign.test(text)) throw new Error("The sign in settings.js was not found.");
fs.writeFileSync(settings, text.replace(sign, () => `const LOGO = "data:image/png;base64,${drawn.sign}";`));
if (fs.existsSync(site)) {
  fs.writeFileSync(path.join(site, "icon.svg"), drawn.svg);
  fs.writeFileSync(path.join(site, "favicon.ico"), icon([16, 32, 48]));
  for (const [name, picture] of [["icon-192", drawn.i192], ["icon-512", drawn.i512], ["apple-touch-icon", drawn.apple]]) fs.writeFileSync(path.join(site, name + ".png"), bytes(picture));
}
try { fs.rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); } catch { console.log("Edge still holds its folder:", work); }
