// Makes every icon of Dust out of dust.png, with Edge: dust.svg, the icon of the program, the sign on Dust's own pages, and the icons of the website.
// Usage: node design/logo/icon.mjs
import { spawn } from "node:child_process";
import fs from "node:fs";
import { createServer } from "node:http";
import os from "node:os";
import path from "node:path";
const here = import.meta.dirname, root = path.join(here, "../.."), site = path.join(root, "dust-browser-web/public");
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
// The black tile. An iPhone rounds the corners itself.
const tile = round => `<rect width="512" height="512"${round ? ' rx="118"' : ""} fill="url(#bg)"/>`;
const ground = `<linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#3a3b42"/><stop offset="1" stop-color="#0e0f13"/></linearGradient>`;
const shade = (id, from, to) => `<linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient>`;
// Small sizes get a bigger planet, fewer waves and larger specks, so they stay clear.
const small = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><defs>${ground}${shade("a", "#f2f3f6", "#fff")}${shade("b", "#c3c5ce", "#fff")}${shade("c", "#a4a6b0", "#fff")}
<clipPath id="disc"><path d="M395 170A400 400 0 1 0 910 600Q850 590 800 520T690 440T600 300T480 240Z"/></clipPath></defs>${tile(true)}
<svg x="38" y="36" width="440" height="440" viewBox="100 88 872 872"><g clip-path="url(#disc)"><rect x="100" y="140" width="820" height="330" fill="url(#a)"/>
<path d="M100 570C230 390 300 350 440 325S580 260 660 200L960 560V960H100Z" fill="url(#b)"/><path d="M130 800C270 570 360 580 520 560S700 450 800 350L960 960H100Z" fill="url(#c)"/>
<path d="M270 920C390 800 520 830 660 750S830 640 960 560V960H270Z" fill="#8f919b"/></g>
<g fill="#fff"><circle cx="570" cy="190" r="34"/><circle cx="800" cy="410" r="38"/><circle cx="700" cy="290" r="40"/><circle cx="905" cy="490" r="32"/><circle cx="800" cy="200" r="28"/><circle cx="905" cy="330" r="24"/></g></svg></svg>`;
const work = fs.mkdtempSync(path.join(os.tmpdir(), "dust-icon-"));
const large = (planet, round) => `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><defs>${ground}</defs>${tile(round)}<image x="56" y="56" width="400" height="400" href="${planet}"/></svg>`;
const page = `<!doctype html><meta charset="utf-8"><body><script>
const ground = ${JSON.stringify(ground)}, tile = ${tile}, large = ${large};
const load = async src => { const i = new Image; i.src = src; await i.decode(); return i; };
const drawn = (picture, size) => { const c = document.createElement("canvas"); c.width = c.height = size; const x = c.getContext("2d"); x.imageSmoothingQuality = "high"; x.drawImage(picture, 0, 0, size, size); return c; };
const vector = text => load("data:image/svg+xml," + encodeURIComponent(text));
(async () => {
  // The sand becomes white, and its shadows gray.
  const whole = drawn(await load(${JSON.stringify("data:image/png;base64," + fs.readFileSync(path.join(here, "dust.png")).toString("base64"))}), 1024), pen = whole.getContext("2d"), data = pen.getImageData(0, 0, 1024, 1024), p = data.data;
  for (let i = 0; i < p.length; i += 4) {
    const light = (.3 * p[i] + .59 * p[i + 1] + .11 * p[i + 2]) / 255, v = 138 + 117 * Math.max(0, Math.min(1, (light - .4) / .46)) ** .75;
    p[i] = v; p[i + 1] = v + 1; p[i + 2] = Math.min(255, v + 5);
  }
  pen.putImageData(data, 0, 0);
  const cut = document.createElement("canvas"); cut.width = cut.height = 640;
  const x = cut.getContext("2d"); x.imageSmoothingQuality = "high"; x.drawImage(whole, 86, 22, 936, 936, 0, 0, 640, 640);
  const svg = large(cut.toDataURL("image/webp", .9), true), big = await vector(svg), square = await vector(large(cut.toDataURL("image/png"), false)), little = await vector(${JSON.stringify(small)});
  const raw = c => { const b = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let s = ""; for (const v of b) s += String.fromCharCode(v); return btoa(s); };
  const png = (picture, size) => drawn(picture, size).toDataURL("image/png").split(",")[1];
  await fetch("/done", { method: "POST", body: JSON.stringify({ svg, raw: ${JSON.stringify(sizes)}.filter(s => s < 256).map(s => raw(drawn(s <= 32 ? little : big, s))), whole: png(big, 256), sign: png(little, 64), i192: png(big, 192), i512: png(big, 512), apple: png(square, 180) }) });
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
fs.rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
