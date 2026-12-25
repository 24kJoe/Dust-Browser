// Draws crates/browser/assets/dust.ico with Edge, one picture per size.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
// Small sizes get a bigger planet, a thicker ring and no specks, so they stay clear.
const draw = small => {
  const ring = small ? 46 : 32, r = small ? 138 : 124, rx = small ? 212 : 196;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><defs>
<linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#444447"/><stop offset="1" stop-color="#0f0f10"/></linearGradient>
<linearGradient id="p" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#d2d2d6"/><stop offset="1" stop-color="#77777c"/></linearGradient>
<clipPath id="front"><rect x="0" y="256" width="512" height="200"/></clipPath></defs>
<rect width="512" height="512" rx="118" fill="url(#bg)"/><rect x="7" y="7" width="498" height="498" rx="111" fill="none" stroke="#fff" stroke-opacity=".22" stroke-width="14"/>
<g transform="rotate(-28 256 256)" fill="none" stroke="#fff" stroke-width="${ring}" stroke-linecap="round">
<path d="M${256 - rx} 256A${rx} ${rx * 0.327} 0 0 1 ${small ? 300 : 330} ${small ? 190 : 197}"/><circle cx="256" cy="256" r="${r}" fill="url(#p)" stroke="none"/>
<ellipse cx="256" cy="256" rx="${rx}" ry="${rx * 0.327}" clip-path="url(#front)"/>
<g fill="#fff" stroke="none"><circle cx="${256 + rx}" cy="256" r="${ring / 2}"/>${small ? "" : '<circle cx="424" cy="212" r="13"/><circle cx="394" cy="192" r="9"/>'}</g></g></svg>`;
};
const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const work = fs.mkdtempSync(path.join(os.tmpdir(), "dust-icon-")), page = path.join(work, "page.html");
fs.writeFileSync(path.join(import.meta.dirname, "dust.svg"), draw(false));
// One transparent picture with every size side by side, then cut into pieces.
const svgs = [draw(true), draw(false)].map(v => "data:image/svg+xml," + encodeURIComponent(v));
let x = 0;
const spots = sizes.map(s => { const spot = [x, s]; x += s + 8; return spot; });
fs.writeFileSync(page, `<body style="margin:0;background:transparent">` + spots.map(([left, s]) => `<img src="${svgs[s <= 32 ? 0 : 1]}" style="position:absolute;top:0;left:${left}px;width:${s}px;height:${s}px">`).join(""));
const quiet = { stdio: "ignore", timeout: 30000 };
execFileSync("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", ["--headless=new", "--disable-gpu", `--user-data-dir=${path.join(work, "profile")}`, "--force-device-scale-factor=1",
  "--default-background-color=00000000", `--window-size=${x + 100},500`, `--screenshot=${path.join(work, "all.png")}`, pathToFileURL(page).href], quiet);
fs.writeFileSync(path.join(work, "cut.ps1"), `Add-Type -AssemblyName System.Drawing
$all = New-Object Drawing.Bitmap "$PSScriptRoot\\all.png"
` + spots.map(([left, s]) => `$one = $all.Clone((New-Object Drawing.Rectangle ${left}, 0, ${s}, ${s}), 'Format32bppArgb'); $one.Save("$PSScriptRoot\\${s}.png")
$d = $one.LockBits((New-Object Drawing.Rectangle 0, 0, ${s}, ${s}), 'ReadOnly', 'Format32bppArgb'); $raw = New-Object byte[] ${s * s * 4}; [Runtime.InteropServices.Marshal]::Copy($d.Scan0, $raw, 0, $raw.Length); $one.UnlockBits($d); [IO.File]::WriteAllBytes("$PSScriptRoot\\${s}.raw", $raw)`).join("\n") + "\n$all.Dispose()\n");
execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(work, "cut.ps1")], quiet);
// Only the largest is compressed: older programs cannot read compressed small ones.
const pictures = sizes.map(s => {
  if (s === 256) return fs.readFileSync(path.join(work, s + ".png"));
  const raw = fs.readFileSync(path.join(work, s + ".raw")), info = Buffer.alloc(40);
  info.writeUInt32LE(40, 0); info.writeInt32LE(s, 4); info.writeInt32LE(s * 2, 8); info.writeUInt16LE(1, 12); info.writeUInt16LE(32, 14);
  const rows = Array.from({ length: s }, (_, y) => raw.subarray((s - 1 - y) * s * 4, (s - y) * s * 4)); // stored from the bottom up
  return Buffer.concat([info, ...rows, Buffer.alloc(Math.ceil(s / 32) * 4 * s)]); // and an empty mask
});
const head = Buffer.alloc(6 + 16 * sizes.length);
head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
let at = head.length;
sizes.forEach((s, i) => {
  const o = 6 + 16 * i;
  head[o] = head[o + 1] = s % 256; head.writeUInt16LE(1, o + 4); head.writeUInt16LE(32, o + 6);
  head.writeUInt32LE(pictures[i].length, o + 8); head.writeUInt32LE(at, o + 12); at += pictures[i].length;
});
fs.writeFileSync(path.join(import.meta.dirname, "../../crates/browser/assets/dust.ico"), Buffer.concat([head, ...pictures]));
fs.rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
