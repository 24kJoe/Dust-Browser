// Drives the real browser through its debugging port, against a server on this computer.
// Usage: node tests/drive.mjs [--keys] [--part=1|2|3|4|5|6|7] (the parts do not need each other and can run at the same time)
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createHash, generateKeyPairSync, sign } from "node:crypto";

const withKeys = process.argv.includes("--keys"); // takes over the screen and keyboard
const exe = path.resolve("target/debug/dust.exe");
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "browser-drive-"));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const stamp = Date.now();
const plainRequests = [];
const pages = {
  "/": `<title>Home</title><h1>Home page</h1><p>needle one needle two needle</p>`,
  "/second": `<title>Second</title>second`,
  "/evil-title": `<title>&lt;img src=x onerror="document.title='HACKED'"&gt;</title>x`,
  "/link": `<title>Link</title><body style="margin:0"><a href="/second" style="display:block;height:100vh">link</a>`,
  "/box": `<title>Box</title><input id="box" autofocus><p style="height:3000px">needle needle`,
  "/icon": `<title>Icon</title><link rel="icon" href="/dot.png"><input id="box" value="hello world"><p>text</p>`,
  "/article": `<title>Story</title><meta name="author" content="A. Writer"><nav><p>${"Menu words that nobody wants to read here at all. ".repeat(3)}</p></nav><article><h1>The story</h1>${["First", "Second", "Third", "Fourth"].map(n => `<p>${n} part. ${"This is a sentence of the story, long enough to read. ".repeat(6)}</p>`).join("")}<h2>&lt;b&gt;Later&lt;/b&gt;</h2><blockquote>Someone said it.</blockquote><pre>let x = 1;</pre></article><footer><p>${"Footer words. ".repeat(9)}</p></footer>`,
  "/busy": `<title>Busy</title><script>window.n = 0; setInterval(() => n++, 50)</script>`,
  "/player": `<title>Player</title><audio id="a" loop src="/tone.wav"></audio><script>navigator.mediaSession.metadata = new MediaMetadata({ title: "A <b>song</b>", artist: "The band" })</script>`,
  "/login": `<title>Login</title><form action="/second"><input id="user" name="user" autocomplete="username"><input id="pass" type="password" name="pass" autocomplete="current-password"><button id="go">Go</button></form>`,
  "/popup": `<title>Popup</title><script>window.open("/second")</script>`,
};
// Twenty seconds of a very quiet tone.
const tone = (n => { const b = Buffer.alloc(44 + n * 2); b.write("RIFF", 0); b.writeUInt32LE(36 + n * 2, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(8000, 24); b.writeUInt32LE(16000, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write("data", 36); b.writeUInt32LE(n * 2, 40); for (let i = 0; i < n; i++) b.writeInt16LE(Math.round(40 * Math.sin(i / 4)), 44 + i * 2); return b; })(160000);
// A store on this computer, whose files are signed like those of Chrome's store.
const crxFiles = new Map(), storeRequests = [];
function makeCrx(files, { spoil = false } = {}) {
  const { publicKey, privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
  const key = publicKey.export({ type: "spki", format: "der" }), hash = createHash("sha256").update(key).digest().subarray(0, 16);
  const id = [...hash].flatMap(b => [b >> 4, b & 15]).map(n => String.fromCharCode(97 + n)).join("");
  const own = fs.mkdtempSync(path.join(dir, "crx-")), zip = own + ".zip";
  for (const [name, text] of Object.entries(files)) { fs.mkdirSync(path.dirname(path.join(own, name)), { recursive: true }); fs.writeFileSync(path.join(own, name), text); }
  execFileSync("C:/Windows/System32/tar.exe", ["-a", "-cf", zip, "-C", own, ...new Set(Object.keys(files).map(n => n.split("/")[0]))]);
  const field = (n, data) => { const out = []; for (let v of [n * 8 + 2, data.length]) { while (v >= 128) { out.push(v % 128 + 128); v = Math.floor(v / 128); } out.push(v); } return Buffer.concat([Buffer.from(out), data]); };
  const size = n => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; };
  const archive = fs.readFileSync(zip), about = field(1, hash);
  const signature = sign("sha256", Buffer.concat([Buffer.from("CRX3 SignedData\0"), size(about.length), about, archive]), privateKey);
  const header = Buffer.concat([field(2, Buffer.concat([field(1, key), field(2, signature)])), field(10000, about)]);
  if (spoil) archive[archive.length - 1] ^= 1;
  return { id, file: Buffer.concat([Buffer.from("Cr24"), size(3), size(header.length), header, archive]) };
}
const server = createServer((req, res) => {
  if (req.url.startsWith("/service/update2/crx")) {
    storeRequests.push(req.url);
    const file = crxFiles.get(/id%3D([a-p]{32})/.exec(req.url)?.[1]);
    res.writeHead(file ? 200 : 404);
    return res.end(file);
  }
  if (req.url.startsWith("/detail/")) { res.writeHead(200, { "Content-Type": "text/html" }); return res.end("<title>In the store</title><button style='position:fixed;left:40px;top:40px'>Add to Chrome</button>"); }
  if (!req.headers.host.startsWith("127.")) plainRequests.push(req.headers.host + req.url);
  if (req.url.startsWith("/file/")) {
    res.writeHead(200, { "Content-Type": "application/octet-stream", "Content-Disposition": `attachment; filename="${req.url.slice(6)}"` });
    return res.end("harmless text");
  }
  if (req.url === "/dot.png") { res.writeHead(200, { "Content-Type": "image/png" }); return res.end(Buffer.from("iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGM4YSNCEmIY1TCqYfhqAACQMxgQN89sbgAAAABJRU5ErkJggg==", "base64")); }
  if (req.url === "/tone.wav") { res.writeHead(200, { "Content-Type": "audio/wav", "Accept-Ranges": "none" }); return res.end(tone); }
  if (req.url === "/204") { res.writeHead(204); return res.end(); }
  if (req.url === "/to-insecure") { res.writeHead(302, { Location: "http://redirected.test/page" }); return res.end(); }
  if (req.url === "/slow-file") {
    res.writeHead(200, { "Content-Type": "application/octet-stream", "Content-Length": 1e6, "Content-Disposition": `attachment; filename="slow-${stamp}.bin"` });
    return res.write("x".repeat(1000));
  }
  res.writeHead(200, { "Content-Type": "text/html" });
  res.end(pages[req.url] ?? "<title>Other</title>other");
});
const silent = net.createServer(s => s.on("error", () => {})); // accepts, never answers
const listen = s => new Promise(r => s.listen(0, "127.0.0.1", () => r(s.address().port)));
const port = await listen(server), silentPort = await listen(silent);
const base = `http://127.0.0.1:${port}`;

const wantedPart = Number(process.argv.find(a => a.startsWith("--part="))?.slice(7) ?? 0);
let debugPort, child;
async function launch(...more) {
  debugPort = 9400 + 100 * (wantedPart || 0) + Math.floor(Math.random() * 100); // parts run at the same time
  child = spawn(exe, ["--data-dir", dir, ...more], { env: { ...process.env, ...(withKeys ? {} : { BROWSER_TEST_BACKGROUND: "1", BROWSER_TEST_STORE: base, BROWSER_TEST_MOUSE: path.join(dir, "mouse"), BROWSER_TEST_LEFT: String(5000 + 3000 * wantedPart), BROWSER_TEST_SLEEP_MS: process.env.BROWSER_TEST_SLEEP_MS ?? "3600000" }), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
    `--remote-debugging-port=${debugPort} --host-resolver-rules="MAP silent.test:443 127.0.0.1:${silentPort},MAP *.test 127.0.0.1:${port}"` } });
  const mine = child;
  mine.stderr.on("data", d => console.log(`      browser: ${d}`));
  mine.on("exit", code => { if (!mine.stopping) console.log(`      BROWSER EXITED with code ${code}`); });
  await until("window ready", async () => (await uis()).length === 1 && await run(await ui(), "!!state && state.type === \"state\""), 15000);
}
const targets = async () => { try { return (await (await fetch(`http://127.0.0.1:${debugPort}/json`, { signal: AbortSignal.timeout(3000) })).json()).filter(t => t.type === "page"); } catch { return []; } };
const uis = async () => (await targets()).filter(t => t.url === "https://browser-ui.invalid/");
const popup = async () => (await targets()).find(t => t.url === "https://browser-ui.invalid/menu"); // menus, suggestions and questions
const popupText = async () => run(await popup(), `document.getElementById("root").innerText`);
const popupOpen = async (part = "") => until(`popup with "${part}"`, async () => { const t = await popupText(); return t && t.includes(part) && t; });
const popupGone = async () => until("popup closed", async () => !(await popupText()));
const popupKey = async (key, code = 0) => { for (const type of ["keyDown", "keyUp"]) await cdp(await popup(), "Input.dispatchKeyEvent", { type, key, windowsVirtualKeyCode: code }); };
const pick = async label => run(await popup(), `[...document.querySelectorAll("#root button")].find(b => (b.querySelector("span:not(.icon):not(.pic)") ?? b).textContent === ${JSON.stringify(label)}).click()`);
const type = async (selector, text) => run(await ui(), `(b => { b.focus(); b.value = ${JSON.stringify(text)}; b.dispatchEvent(new InputEvent("input", { bubbles: true })); })(document.querySelector(${JSON.stringify(selector)}))`);
const uiKey = async (selector, key) => run(await ui(), `document.querySelector(${JSON.stringify(selector)}).dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }))`);
const sockets = new Map();
let nextId = 1;
async function cdp(target, method, params = {}) {
  let s = sockets.get(target.id);
  if (!s) {
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    s = { ws, waiting: new Map() };
    ws.onmessage = m => { const d = JSON.parse(m.data); s.waiting.get(d.id)?.(d); s.waiting.delete(d.id); };
    ws.onclose = () => { sockets.delete(target.id); s.waiting.forEach(f => f({ error: "closed" })); };
    await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = () => no(new Error("no connection to the page")); setTimeout(() => no(new Error("the page did not answer")), 5000); });
    sockets.set(target.id, s);
  }
  const id = nextId++;
  return new Promise(r => { s.waiting.set(id, r); setTimeout(() => r({ error: "timeout" }), 5000); s.ws.send(JSON.stringify({ id, method, params })); });
}
async function run(target, expression, options = {}) {
  const r = await cdp(target, "Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, ...options });
  if (r.error || r.result.exceptionDetails) throw new Error(JSON.stringify(r.error ?? r.result.exceptionDetails.exception?.description));
  return r.result.result.value;
}
let front = 0; // which window
const ui = async () => (await uis())[front];
const state = async () => run(await ui(), "state");
const send = async (cmd, data = {}) => run(await ui(), `send(${JSON.stringify(cmd)}, ${JSON.stringify(data)})`);
const click = async selector => { await sleep(650); return run(await ui(), `document.querySelector(${JSON.stringify(selector)}).click()`); };
const clickText = async text => { await sleep(650); return run(await ui(), `[...document.querySelectorAll("button")].find(b => b.textContent === ${JSON.stringify(text)}).click()`); };
const site = async part => (await targets()).find(t => t.url.includes(part) && !t.url.startsWith("https://browser-ui"));
async function until(what, check, ms = 8000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try { last = await check(); if (last) return last; } catch (e) { last = e.message; }
    await sleep(80);
  }
  throw new Error(`timed out waiting for: ${what} (last: ${JSON.stringify(last)})`);
}
const go = async (text, title) => { await send("go", { text }); if (title) await until(`page "${title}"`, async () => { const s = await state(); return !s.loading && s.view === "web" && s.tabs.find(t => t.id === s.active).title === title; }); };
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: got ${JSON.stringify(a)}, expected ${JSON.stringify(b)}`); };

// Real keys, through one helper that refuses to type when the test window is not in front.
let typist, reply;
const ask = line => new Promise((ok, no) => {
  if (!typist) {
    typist = spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "keys.ps1"), "-ProcessId", child.pid]);
    let text = "";
    typist.stdout.on("data", d => { text += d; const at = text.indexOf("\n"); if (at >= 0) { reply(text.slice(0, at).trim()); text = text.slice(at + 1); } });
  }
  const late = setTimeout(() => no(new Error("the key helper did not answer")), 10000);
  reply = answer => { clearTimeout(late); ok(answer); };
  typist.stdin.write(line + "\n");
});
const keys = async text => { const got = await ask("keys " + text); if (got !== "sent") throw new Error("the browser window was " + got); await sleep(120); };

let failed = 0, part = 1;
const only = process.argv.find(a => a.startsWith("--only="))?.slice(7);
async function test(name, body) {
  if ((only && !new RegExp(only).test(name)) || (wantedPart && wantedPart !== part)) return;
  const at = Date.now();
  try { await body(); console.log(`ok    ${name} (${Date.now() - at} ms)`); }
  catch (e) { failed++; console.log(`FAIL  ${name}\n      ${e.message}`); }
}
const stop = async () => { child.stopping = true; try { execFileSync("taskkill", ["/PID", child.pid, "/T", "/F"], { stdio: "ignore" }); } catch {} sockets.clear(); await sleep(700); };
const downloads = path.join(os.homedir(), "Downloads");

await launch();
try {
if (withKeys) {
  const view = async name => until(name, async () => (await state()).view === name);
  const count = async n => until(n + " tabs", async () => (await state()).tabs.length === n);
  const at = async i => until("tab " + i, async () => { const s = await state(); return s.tabs.findIndex(t => t.id === s.active) === i; });
  const inAddress = async () => until("cursor in the address bar", async () => run(await ui(), 'document.hasFocus() && document.activeElement.id === "address"'));
  const page = async part => (await targets()).find(t => t.url === base + part);
  const inPage = async part => until("keyboard in the page", async () => run(await page(part), "document.hasFocus()"));
  const raise = async () => { for (let i = 0; i < 6; i++) { if (await ask("raise") === "sent") return; await sleep(700); } throw new Error("the test window could not come to the front"); };
  const key = async (name, body) => test(name, async () => { await raise(); await body(); });
  const zoom = async () => run(await page("/box"), "devicePixelRatio");
  await go(base + "/box", "Box"); // before the window has ever been in front
  await test("a page has the keyboard when its window first comes to the front", async () => { await ask("minimize"); await raise(); await inPage("/box"); });
  await key("Ctrl+T, then typing at once goes into an empty address bar", async () => {
    await go(base + "/box", "Box"); await keys("^t"); await count(2); await inAddress();
    await keys("abc"); same(await run(await ui(), '$("address").value'), "abc", "address bar");
  });
  await key("Ctrl+W, Ctrl+Shift+T, Ctrl+F4", async () => {
    await keys("^w"); await count(1); await go(base + "/box", "Box"); await keys("^t"); await count(2);
    await go(base + "/second", "Second"); await keys("^{F4}"); await count(1); await keys("^+t"); await count(2);
    await until("reopened", async () => (await state()).tabs[1].title === "Second");
  });
  await key("Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PageUp/Down, Ctrl+1, Ctrl+9", async () => {
    await keys("^t"); await count(3); await at(2);
    for (const [k, i] of [["^{TAB}", 0], ["^+{TAB}", 2], ["^{PGUP}", 1], ["^{PGDN}", 2], ["^1", 0], ["^9", 2], ["^2", 1]]) { await keys(k); await at(i); }
  });
  await key("Ctrl+Shift+PageUp/Down move the tab", async () => { await keys("^+{PGUP}"); await at(0); await keys("^+{PGDN}"); await at(1); await keys("^9"); await keys("^w"); await count(2); await keys("^1"); await at(0); });
  await key("Ctrl+L, Alt+D and F6 go to the address bar, and Esc goes back to the page", async () => {
    for (const k of ["^l", "%d", "{F6}"]) { await keys(k); await inAddress(); await keys("{ESC}"); await inPage("/box"); }
  });
  await key("Ctrl+A, C, X, V, Z and Y work in a page", async () => {
    const t = await page("/box");
    await run(t, 'window.seen = []; box = document.querySelector("#box"); box.value = ""; box.focus(); for (const n of ["copy", "cut", "paste"]) box.addEventListener(n, e => { seen.push(n); if (n === "paste") e.preventDefault(); }); 0');
    await keys("hello"); await keys("^a"); same(await run(t, "box.selectionEnd - box.selectionStart"), 5, "selected");
    await keys("{END}"); await keys("^c"); await keys("^x"); await keys("^v"); same(await run(t, "seen"), ["copy", "cut", "paste"], "events");
    await keys("^z"); same(await run(t, "box.value.length < 5"), true, "undone"); await keys("^y"); same(await run(t, "box.value"), "hello", "redone");
  });
  await key("Ctrl+F, Enter, F3 and Esc", async () => {
    await keys("^f"); await until("find box", async () => run(await ui(), 'document.hasFocus() && document.activeElement.id === "find-text"'));
    await keys("needle"); await until("matches", async () => (await state()).find?.count === 2);
    const a = (await state()).find.index; await keys("{ENTER}"); await until("next", async () => (await state()).find.index !== a);
    await keys("{F3}"); await until("next again", async () => (await state()).find.index === a);
    await keys("{ESC}"); await until("closed", async () => !(await state()).find); await inPage("/box");
  });
  await key("Ctrl+Plus, Ctrl+Minus and Ctrl+0", async () => {
    const a = await zoom(); await keys("^{+}"); await until("bigger", async () => await zoom() > a);
    await keys("^0"); await until("normal", async () => await zoom() === a); await keys("^-"); await until("smaller", async () => await zoom() < a); await keys("^0");
  });
  await key("Ctrl+R, F5, Ctrl+Shift+R and Ctrl+F5 reload", async () => {
    for (const k of ["^r", "{F5}", "^+r", "^{F5}"]) { await run(await page("/box"), "window.mark = 1"); await keys(k); await until(k, async () => run(await page("/box"), "window.mark === undefined && document.readyState === 'complete'")); }
  });
  await key("Alt+Left, Alt+Right and Alt+Home", async () => {
    await go(base + "/second", "Second"); await keys("%{LEFT}"); await until("back", async () => (await state()).address.endsWith("/box"));
    await keys("%{RIGHT}"); await until("forward", async () => (await state()).address.endsWith("/second"));
    await keys("%{HOME}"); await view("start"); await inAddress(); await keys("^k"); await inAddress(); await keys("%{LEFT}"); await view("web");
  });
  await key("Ctrl+H, Ctrl+J, Ctrl+Shift+O, Ctrl+Comma and F1", async () => {
    for (const [k, v] of [["^h", "history"], ["^j", "downloads"], ["^+o", "favorites"], ["^,", "settings"], ["{F1}", "shortcuts"]]) { await keys(k); await view(v); }
    await keys("%{LEFT}"); await view("web");
  });
  await key("Ctrl+D adds and removes a favorite", async () => { await keys("^d"); await until("added", async () => (await state()).favorite); await keys("^d"); await until("removed", async () => !(await state()).favorite); });
  await key("F11 turns full screen on and off", async () => { await keys("{F11}"); await until("on", async () => (await state()).fullscreen); await keys("{F11}"); await until("off", async () => !(await state()).fullscreen); });
  await key("Ctrl+Enter and Alt+Enter in the address bar", async () => {
    const n = (await state()).tabs.length; await keys("^l"); await inAddress(); await keys(base.replace("http://", "") + "/second"); await keys("%{ENTER}"); await count(n + 1); await keys("^w"); await count(n);
    await run(await ui(), "window.sent = []; const real = chrome.webview.postMessage.bind(chrome.webview); chrome.webview.postMessage = m => { sent.push(m.text); if (m.cmd !== 'go') real(m); }; window.undo = () => { chrome.webview.postMessage = real; }; 0");
    await keys("^l"); await inAddress(); await keys("example"); await keys("^{ENTER}");
    const sent = await run(await ui(), "undo(); sent"); same(sent.includes("www.example.com"), true, "www.example.com");
  });
  await key("Ctrl+click opens a tab in the background", async () => {
    await go(base + "/link", "Link"); const s = await state(); same(await ask("click"), "sent", "click");
    await count(s.tabs.length + 1); await sleep(400); same((await state()).active, s.active, "front tab"); await until("loaded behind", async () => (await state()).tabs.some(t => t.title === "Second" && t.id !== s.active));
  });
  await key("Ctrl+Shift+Delete asks first, and Enter means no", async () => { await keys("^+{DEL}"); await popupOpen("signed out"); same(await ask("front"), "BrowserPopup", "question"); await ask("keys {ENTER}"); await popupGone(); await sleep(300); same(await ask("front"), "BrowserWindow", "closed with No"); });
  const inPopup = async () => until("keyboard in the popup", async () => await ask("front") === "BrowserPopup" && run(await popup(), "document.hasFocus()"));
  const front = async () => until("window in front", async () => await ask("front") === "BrowserWindow");
  await key("Alt+F opens the menu, arrows and letters move in it, Esc goes back to the page", async () => {
    await go(base + "/box", "Box"); await keys("%f"); await popupOpen("New tab"); await inPopup();
    await keys("{DOWN}"); same(await run(await popup(), "document.activeElement.innerText.includes('New tab')"), true, "first");
    await keys("{ESC}"); await popupGone(); await front(); await inPage("/box");
    await keys("{F10}"); await popupOpen("New tab"); await inPopup(); await keys("h"); await keys("{ENTER}"); await popupGone(); await view("history"); await front();
    await keys("%{LEFT}"); await view("web"); await inPage("/box");
  });
  await key("Find and Search tabs in the menu get the keyboard", async () => {
    await keys("%f"); await inPopup(); await keys("f"); await keys("f"); await keys("{ENTER}"); await popupGone();
    await until("find box", async () => run(await ui(), 'document.hasFocus() && document.activeElement.id === "find-text"')); await sleep(400);
    same(await run(await ui(), "document.activeElement.id"), "find-text", "still there"); await keys("{ESC}"); await inPage("/box");
    const s = await state(); await keys("^t"); await count(s.tabs.length + 1); await inAddress();
    await keys("%f"); await inPopup(); await keys("s"); await keys("{ENTER}"); await popupOpen("This tab"); await inPopup(); await sleep(400);
    await keys("box"); await keys("{ENTER}"); await popupGone(); await front(); await until("switched", async () => (await state()).active === s.active); await inPage("/box");
    await send("close_tab", { id: (await state()).tabs.find(t => !s.tabs.some(o => o.id === t.id)).id }); await count(s.tabs.length);
  });
  await key("suggestions leave the keyboard in the address bar, and Down and Enter open one", async () => {
    await go(base + "/box", "Box"); await keys("^l"); await inAddress(); await keys("secon"); await popupOpen("Second"); await inAddress();
    same(await ask("front"), "BrowserWindow", "front"); await until("fills", async () => run(await ui(), "offered.fills.length > 1"));
    await keys("{DOWN}"); await keys("{ENTER}"); await popupGone(); await until("opened", async () => (await state()).address.includes("/second")); await go(base + "/box", "Box");
  });
  await key("copy, cut and paste work from the right-click menu", async () => {
    const t = await page("/box"); await keys("^l"); await inAddress(); await keys("{ESC}"); await inPage("/box");
    await run(t, 'window.seen = []; box = document.querySelector("#box"); box.value = "hello"; box.focus(); for (const n of ["copy", "cut", "paste"]) box.addEventListener(n, e => { seen.push(n); e.preventDefault(); }); 0');
    const [x, y] = await run(t, "(r => [r.left + 20, r.top + r.height / 2])(box.getBoundingClientRect())");
    for (const name of ["Copy", "Cut", "Paste"]) {
      await run(t, "box.select()");
      for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x, y, button: "right", clickCount: 1 });
      await popupOpen("Paste"); await inPopup(); await pick(name); await popupGone(); await inPage("/box");
    }
    await until("events", async () => (await run(t, "seen.length")) === 3); same(await run(t, "seen"), ["copy", "cut", "paste"], "events");
  });
  await key("a menu closes when the window does not have the keyboard any more", async () => { await keys("%f"); await inPopup(); await ask("minimize"); await popupGone(); });
  await key("Ctrl+N and Ctrl+Shift+N open windows, Ctrl+Shift+W closes them", async () => {
    for (const k of ["^n", "^+n"]) { await keys(k); await until("window", async () => (await uis()).length === 2 && (await Promise.all((await uis()).map(u => run(u, "!!state")))).every(Boolean)); await sleep(700); await keys("^+w"); await until("closed", async () => (await uis()).length === 1); await sleep(300); }
  });
  await key("Ctrl+P opens print", async () => { await keys("^p"); await until("print", async () => (await (await fetch(`http://127.0.0.1:${debugPort}/json`, { signal: AbortSignal.timeout(3000) })).json()).some(t => /print/.test(t.url))); await keys("{ESC}"); await sleep(500); });
  await key("the keyboard comes back to the page after minimizing", async () => {
    await go(base + "/box", "Box"); await keys("^l"); await inAddress(); await keys("{ESC}"); await inPage("/box");
    await ask("minimize"); await raise(); await inPage("/box");
    const n = (await state()).tabs.length; await keys("^t"); await count(n + 1); await inAddress();
    await ask("minimize"); await raise(); await keys("^w"); await count(n);
  });
  await key("a tab pulled out with the mouse becomes a window, and goes back when dropped on the tabs", async () => {
    await go(base + "/box", "Box"); await keys("^t"); await go(base + "/second", "Second");
    const { tabs, active } = await state(); const from = tabs.length;
    await run(await page("/second"), "window.mark = 7");
    const dpr = await run(await ui(), "devicePixelRatio");
    const r = await run(await ui(), `(r => [r.left + 60, r.top + r.height / 2])(document.querySelector(".tab[aria-selected=true]").getBoundingClientRect())`);
    const old = (await uis()).map(t => t.id), at = [r[0] * dpr, r[1] * dpr];
    same(await ask(`drag ${at.map(Math.round).join(" ")} 90 230`), "sent", "drag out");
    const added = await until("new window", async () => (await uis()).find(t => !old.includes(t.id)));
    await until("the tab in it", async () => run(added, `state?.tabs.length === 1 && state.tabs[0].id === ${active}`));
    const left = (await uis()).find(t => old.includes(t.id));
    same(await run(left, "state.tabs.length"), from - 1, "tabs left behind");
    same(await run(await page("/second"), "window.mark"), 7, "page not reloaded");
    await sleep(500);
    const n = await run(added, `(r => [r.left + 60, r.top + r.height / 2])(document.querySelector(".tab").getBoundingClientRect())`);
    const back = ask(`drag ${n.map(v => Math.round(v * dpr)).join(" ")} -90 -230`);
    await until("place shown", async () => run(left, '!!document.querySelector("#incoming")'));
    same(await back, "sent", "drag back");
    await until("one window", async () => (await uis()).length === 1);
    await until("tab back", async () => (await state()).tabs.length === from && (await state()).active === active);
    same(await run(await page("/second"), "window.mark"), 7, "still not reloaded");
    await keys("^w"); await count(from - 1);
  });
  // Another program may stand in for Windows' save window, so any window in front of ours counts.
  await key("Ctrl+S opens a save window", async () => {
    await go(base + "/box", "Box"); await keys("^l"); await inAddress(); await keys("{ESC}"); await inPage("/box");
    await keys("^s"); await until("save window", async () => await ask("front") !== "BrowserWindow", 6000);
  });
  typist?.kill();
} else {
  await test("opens a page and shows its address", async () => {
    await go(base, "Home");
    const s = await state();
    same([s.host, s.security, s.tabs.length], [`127.0.0.1:${port}`, "local", 1], "state");
  });
  await test("a website cannot send commands to the browser", async () => {
    await run(await site(base), `try { chrome.webview.postMessage({ cmd: "new_tab" }) } catch {}`);
    await sleep(300);
    same((await state()).tabs.length, 1, "tabs");
    same(await run(await site(base), `Object.keys(window.chrome?.webview?.hostObjects ?? {}).length`), 0, "host objects");
  });
  await test("a website cannot open internal or local files", async () => {
    for (const url of ["edge://settings", "file:///C:/Windows/win.ini"]) await run(await site(base), `void (location.href = ${JSON.stringify(url)})`);
    await sleep(300);
    same((await state()).address, base + "/", "address");
  });
  await test("blocks a pop-up nobody asked for, and opens it on request", async () => {
    await go(base + "/popup", "Popup");
    await until("prompt", async () => (await state()).prompt);
    same((await state()).tabs.length, 1, "tabs");
    await click("#allow");
    await until("second tab", async () => { const s = await state(); return s.tabs.length === 2 && s.tabs[1].title === "Second"; });
    same(await run(await ui(), `$("tabs").hidden`), false, "tab row hidden");
  });
  await test("a clicked pop-up keeps its link to the page that opened it", async () => {
    await run(await site("/popup"), `window.kept = window.open("/second?linked"); 0`, { userGesture: true });
    const t = await until("popup page", () => site("/second?linked"));
    same(await run(t, "window.opener !== null"), true, "opener");
    same((await state()).tabs.length, 3, "tabs");
  });
  await test("a pop-up cannot borrow the name of a site that has not loaded", async () => {
    const from = await site("/popup");
    await run(from, `window.fake = window.open("http://silent.test/bank"); 0`, { userGesture: true });
    await until("pop-up tab", async () => (await state()).tabs.length === 4);
    for (let i = 0; i < 8; i++) {
      const s = await state();
      if (s.view === "web" && (s.address.includes("silent.test") || s.security === "secure")) throw new Error(`shows ${s.address} as ${s.security}`);
      await sleep(100);
    }
    await run(from, `fake.document.body.textContent = "Sign in to your bank"; fake.location = "${base}/204"; 0`);
    await sleep(400);
    const s = await state();
    if (s.address.includes("silent.test") || s.security === "secure") throw new Error(`afterwards shows ${s.address} as ${s.security}`);
    await send("close_tab", { id: s.active });
    await until("closed", async () => (await state()).tabs.length === 3);
  });
  await test("tabs reorder, close and reopen", async () => {
    let s = await state();
    const first = s.tabs[0].id;
    await send("move_tab", { id: first, to: 2 });
    s = await until("move", async () => { const s = await state(); return s.tabs[2].id === first && s; });
    await send("close_tab", { id: s.tabs[0].id });
    await until("close", async () => (await state()).tabs.length === 2);
  });
  await test("asks before sharing location, and remembers the answer for the tab", async () => {
    await go(base, "Home");
    const ask = `new Promise(r => navigator.geolocation.getCurrentPosition(() => r("shared"), e => r(e.code)))`;
    const answer = run(await site(base + "/"), ask, { userGesture: true });
    await until("prompt", async () => (await state()).prompt?.text.includes("know your location"));
    await click("#deny");
    same(await answer, 1, "result");
    same(await run(await site(base + "/"), ask), 1, "second result");
  });
  await test("allowing notifications works", async () => {
    const answer = run(await site(base + "/"), "Notification.requestPermission()", { userGesture: true });
    await until("prompt", async () => (await state()).prompt?.text.includes("show notifications"));
    await click("#allow");
    same(await answer, "granted", "result");
  });
  await test("page titles are shown as text, never run", async () => {
    await go(base + "/evil-title");
    await until("title", async () => (await state()).tabs.some(t => t.title.startsWith("<img")));
    same(await run(await ui(), `document.querySelectorAll("img").length`), 0, "images in the interface");
  });
  await test("leaving a page cancels its question", async () => {
    await send("new_tab");
    await until("start page", async () => (await state()).view === "start");
    await go(base + "/second", "Second");
    run(await site(base + "/second"), `navigator.geolocation.getCurrentPosition(() => {})`, { userGesture: true }).catch(() => {});
    await until("prompt", async () => (await state()).prompt);
    await send("go", { text: base + "/other" });
    await until("next page", async () => (await state()).address === base + "/other");
    same((await state()).prompt, null, "prompt");
  });
  await test("warns before an insecure site and sends it nothing first", async () => {
    await send("go", { text: "http://plain.test/page" });
    await until("warning", async () => (await state()).view === "insecure");
    same(plainRequests, [], "requests sent");
    await clickText("Go back");
    await until("previous page", async () => { const s = await state(); return s.view !== "insecure" && s.host === `127.0.0.1:${port}`; });
    await send("go", { text: "http://plain.test/page" });
    await until("warning again", async () => (await state()).view === "insecure");
    await clickText("Continue anyway");
    await until("insecure page", async () => { const s = await state(); return s.view === "web" && s.security === "insecure" && s.host === "plain.test"; });
    same(plainRequests[0], "plain.test/page", "request");
  });
  await test("insecure links and redirects send nothing before the warning", async () => {
    for (const [host, url] of [["linked.test", "http://linked.test/page"], ["redirected.test", base + "/to-insecure"]]) {
      await go(base, "Home");
      await run(await site(base + "/"), `void (location.href = ${JSON.stringify(url)})`);
      await until(`warning for ${host}`, async () => { const s = await state(); return s.view === "insecure" && s.host === host; });
      same(plainRequests.filter(r => r.startsWith(host)), [], `requests to ${host}`);
    }
    await go(base, "Home");
  });
  await test("a name typed while the last page is still finishing gets the same warning", async () => {
    for (let wait = 0; wait < 100; wait += 6) {
      await go(base, "Home");
      await run(await ui(), `send("go", { text: "${base}/second" }); setTimeout(() => send("go", { text: "hurry.test" }), ${wait})`);
      await until(`warning after ${wait} ms`, async () => { const s = await state(); return s.view === "insecure" && s.host === "hurry.test"; }, 3000);
    }
  });
  await test("a typed name that only works without https offers to continue", async () => {
    await go(base, "Home");
    await send("go", { text: "router.test" });
    await until("warning", async () => { const s = await state(); return s.view === "insecure" && s.host === "router.test"; });
    same(plainRequests.filter(r => r.startsWith("router")), [], "requests");
    await clickText("Continue anyway");
    await until("page", async () => { const s = await state(); return s.view === "web" && s.host === "router.test" && s.security === "insecure"; });
  });
  await test("a click meant for something else cannot answer a question", async () => {
    await send("new_tab");
    await until("start page", async () => (await state()).view === "start");
    await go(base + "/second", "Second");
    run(await site(base + "/second"), `navigator.geolocation.getCurrentPosition(() => {})`, { userGesture: true }).catch(() => {});
    await until("prompt", async () => (await state()).prompt);
    await run(await ui(), `$("allow").click(); send("answer", { id: 0, allow: true })`);
    await sleep(250);
    same(!!(await state()).prompt, true, "question still open");
    await click("#deny");
    await until("answered", async () => !(await state()).prompt);
    await send("close_tab", { id: (await state()).active });
  });
  await test("warns when the secure address never answers", async () => {
    await send("go", { text: "http://silent.test/" });
    await until("warning", async () => (await state()).view === "insecure", 14000);
    await clickText("Go back");
  });
  await test("downloads a file and marks it as from the internet", async () => {
    await go(base, "Home");
    const name = `browser-test-${stamp}.txt`;
    await send("go", { text: `${base}/file/${name}` });
    const d = await until("download", async () => (await state()).downloads.find(d => d.name === name && d.done));
    same(fs.readFileSync(path.join(downloads, name), "utf8"), "harmless text", "content");
    if (!fs.readFileSync(path.join(downloads, name) + ":Zone.Identifier", "utf8").includes("ZoneId=3")) throw new Error("not marked as from the internet");
    if (!d.status.startsWith("Done")) throw new Error(d.status);
    await until("page still there", async () => { const s = await state(); return s.host === `127.0.0.1:${port}` && !s.loading; });
  });
  await test("a disguised program waits for an answer before it is kept", async () => {
    const name = `browser-test-${stamp}.pdf.exe`;
    await send("go", { text: `${base}/file/${name}` });
    const d = await until("question", async () => (await state()).downloads.find(d => d.name === name && d.status.includes("download prompt")));
    await send("download_open", { id: d.id });
    await sleep(300);
    same((await state()).downloads.find(x => x.id === d.id).done, false, "finished");
    await send("download_cancel", { id: d.id });
    await until("canceled", async () => (await state()).downloads.find(x => x.id === d.id).status === "Canceled");
  });
  await test("a program download from a new tab can still be answered", async () => {
    await go(base, "Home");
    const count = (await state()).tabs.length;
    await run(await site(base + "/"), `window.open("/file/tab-browser-test-${stamp}.exe"); 0`, { userGesture: true });
    const d = await until("download", async () => (await state()).downloads.find(d => d.name.startsWith("tab-browser")));
    same((await state()).view, "web", "view that holds the prompt");
    await send("show_downloads");
    await clickText("Review");
    await until("back at the prompt", async () => (await state()).view === "web");
    await send("download_cancel", { id: d.id });
    await until("canceled", async () => !(await state()).downloads.find(x => x.id === d.id).active);
    await until("the empty tab closes once answered", async () => (await state()).tabs.length === count);
  });
  await test("closing a tab lets its download continue; cancel stops it", async () => {
    await send("new_tab");
    await until("start page", async () => (await state()).view === "start");
    await go(base + "/second", "Second");
    const id = (await state()).active;
    await send("go", { text: base + "/slow-file" });
    const slow = async () => (await state()).downloads.find(d => d.name.startsWith("slow-"));
    await until("started", async () => (await slow())?.active);
    await send("close_tab", { id });
    await sleep(500);
    same((await slow()).active, true, "still downloading");
    await send("download_cancel", { id: (await slow()).id });
    await until("canceled", async () => (await slow()).status === "Canceled");
  });
  await test("history lists pages as text", async () => {
    await send("show_downloads");
    await until("downloads view", async () => (await state()).view === "downloads");
    await clickText("Done");
    const lists = await run(await ui(), `new Promise(r => { chrome.webview.addEventListener("message", e => e.data.type === "list" && r(e.data.items.map(i => i.title))); send("library", { kind: "history", query: "" }); })`);
    if (!lists.includes("Home") || !lists.some(t => t.startsWith("<img"))) throw new Error(JSON.stringify(lists));
  });
  await test("find counts matches and moves through them", async () => {
    await go(base, "Home");
    await send("find", { text: "needle" });
    await until("matches", async () => (await state()).find?.count === 3);
    const at = (await state()).find.index;
    await send("find_next");
    await until("next match", async () => (await state()).find.index !== at);
    await send("find_close");
    await until("closed", async () => !(await state()).find);
  });
  await test("a crashed page can be reloaded", async () => {
    await go(base, "Home");
    cdp(await site(base + "/"), "Page.crash");
    await until("crash page", async () => (await state()).view === "crashed");
    sockets.clear();
    await click("#view .primary");
    await until("reloaded", async () => { const s = await state(); return s.view === "web" && s.tabs.some(t => t.title === "Home"); });
  });
  await test("private windows leave no history or cookies", async () => {
    await go(base, "Home");
    await run(await site(base + "/"), `document.cookie = "normal=1; max-age=9999"`);
    const old = (await uis()).map(t => t.id);
    spawn(exe, ["--data-dir", dir, "--private"], { stdio: "ignore" });
    const fresh = await until("private window", async () => (await uis()).find(t => !old.includes(t.id)));
    await until("private state", () => run(fresh, "state?.private"));
    await run(fresh, `send("go", { text: "${base}/second?private" })`);
    const p = await until("private page", () => site("/second?private"));
    await until("loaded", () => run(p, `location.href.includes("private") && document.readyState === "complete"`));
    same(await run(p, "document.cookie"), "", "cookies seen in private");
    await run(p, `document.cookie = "secret=1; max-age=9999"`);
    await run(fresh, `send("close")`);
    await until("private window closed", async () => (await uis()).length === 1);
    same(await run(await site(base + "/"), "document.cookie"), "normal=1", "cookies afterwards");
    for (const f of ["history.json", "session.json"]) if (fs.readFileSync(path.join(dir, f), "utf8").includes("private")) throw new Error(f + " mentions the private page");
  });
  const press = async (target, key, code, vk, modifiers = 2) => {
    for (const type of ["rawKeyDown", "keyUp"]) await cdp(target, "Input.dispatchKeyEvent", { type, modifiers, key, code, windowsVirtualKeyCode: vk });
  };
  // Nothing is selected for copy and cut, and paste is refused, so the real clipboard is never touched.
  const editing = async (target, box) => {
    await cdp(target, "Emulation.setFocusEmulationEnabled", { enabled: true });
    await run(target, `window.seen = []; box = document.querySelector("${box}"); box.focus(); box.value = ""; for (const n of ["copy", "cut", "paste"]) box.addEventListener(n, e => { seen.push(n); if (n === "paste") e.preventDefault(); }); 0`);
    await cdp(target, "Input.insertText", { text: "hello" });
    await press(target, "a", "KeyA", 65);
    await until("Ctrl+A selects", async () => (await run(target, "box.selectionEnd - box.selectionStart")) === 5);
    await run(target, "box.setSelectionRange(5, 5)");
    for (const [key, vk] of [["c", 67], ["x", 88], ["v", 86]]) await press(target, key, "Key" + key.toUpperCase(), vk);
    same(await run(target, "seen"), ["copy", "cut", "paste"], "Ctrl+C, Ctrl+X, Ctrl+V");
    await press(target, "z", "KeyZ", 90);
    same(await run(target, "box.value"), "", "Ctrl+Z undoes");
    await press(target, "y", "KeyY", 89);
    same(await run(target, "box.value"), "hello", "Ctrl+Y redoes");
    await run(target, 'box.blur(); box.value = ""');
    await cdp(target, "Emulation.setFocusEmulationEnabled", { enabled: false });
  };
  part = 2;
  await test("copy, cut, paste, undo, redo and select all work in pages", async () => {
    await go(base + "/icon", "Icon");
    await editing(await site(base + "/icon"), "#box");
  });
  await test("tabs show the site's icon, and never the last site's", async () => {
    const shown = async () => run(await ui(), `!!document.querySelector('.tab[aria-selected=true] img')?.src.startsWith("data:image/png;base64,")`);
    await until("icon", shown);
    await send("go", { text: `http://localhost:59998/closed` });
    await until("error page of another site", async () => (await state()).address === `http://localhost:59998/closed` && !(await state()).loading);
    await sleep(300);
    same(await shown(), false, "the last site's icon");
    await go(base + "/icon", "Icon");
    await until("icon again", shown);
  });
  await test("the homepage shows the time, favorites and frequent sites", async () => {
    await go(base + "/second", "Second"); await go(base + "/icon", "Icon"); // a site is frequent from the second visit
    await send("shortcut", { name: "favorite" });
    await until("star", async () => (await state()).favorite);
    await send("shortcut", { name: "home" });
    await until("homepage", async () => (await state()).view === "start");
    await until("favorite with its icon", async () => run(await ui(), `document.querySelector(".tile .face img") && document.querySelector(".tile .open span").textContent === "Icon"`));
    same(await run(await ui(), `/\\d/.test(document.querySelector(".clock").textContent)`), true, "clock");
    await editing(await ui(), "#home-search");
    await send("back");
    await until("back to the page", async () => { const s = await state(); return s.view === "web" && s.address.endsWith("/icon"); });
    await send("shortcut", { name: "home" });
    await until("homepage again", async () => (await state()).view === "start");
    await click(".tile .remove");
    await until("removed", async () => (await state()).favorites.length === 0);
    await until("now listed as frequent", async () => run(await ui(), `[...document.querySelectorAll("#sites h2")].some(h => h.textContent === "Frequently visited")`));
    await send("set_frequent", { on: false });
    await until("frequent sites hidden", async () => run(await ui(), `![...document.querySelectorAll("#sites h2")].some(h => h.textContent === "Frequently visited")`));
    await send("set_frequent", { on: true });
    await send("close_view");
  });
  await test("tabs pin, duplicate, mute, move and close in groups", async () => {
    await go(base, "Home");
    const id = (await state()).active;
    const act = action => send("tab_action", { id, action });
    await act("duplicate");
    await until("copy", async () => { const s = await state(); return s.active !== id && s.tabs.filter(t => t.title === "Home").length >= 2 && !s.loading; });
    await act("pin");
    await until("pinned first", async () => { const [t] = (await state()).tabs; return t.id === id && t.pinned; });
    await send("move_tab", { id, to: 3 });
    await sleep(200);
    same((await state()).tabs[0].id, id, "a pinned tab stays with the pinned ones");
    await act("mute");
    await until("muted", async () => (await state()).tabs[0].muted);
    same(await run(await ui(), `document.querySelector(".tab.pinned .sound").hidden`), false, "sound button");
    await act("mute");
    await until("unmuted", async () => !(await state()).tabs[0].muted);
    await send("new_tab"); await send("new_tab");
    const last = await until("tabs", async () => { const s = await state(); return s.view === "start" && s.active; });
    await send("tab_action", { id: last, action: "close_others" });
    await until("only pinned and last", async () => (await state()).tabs.length === 2);
    await send("shortcut", { name: "move_tab_left" });
    await sleep(200);
    same((await state()).tabs[0].id, id, "pinned stays first");
    await send("tab_action", { id: last, action: "close" });
    await until("one left", async () => (await state()).tabs.length === 1);
    await go(base, "Home");
  });
  const mouse = async (type, x, y) => cdp(await ui(), "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const middles = async () => run(await ui(), `[...document.querySelectorAll(".tab:not(.closing)")].map(t => (r => [r.left + r.width / 2, r.top + r.height / 2, r.width])(t.getBoundingClientRect()))`);
  const still = async () => until("animations over", async () => run(await ui(), `!document.querySelector(".closing") && !$("tabs").getAnimations({ subtree: true }).some(a => a.playState === "running" && a.animationName !== "spin")`));
  await test("the lock opens the connection's details, and they close with the page", async () => {
    await go(base, "Home");
    await click("#security");
    await until("details", async () => run(await ui(), `!$("details").hidden && $("details-title").textContent === "This page comes from this computer"`));
    await go(base + "/second", "Second");
    same(await run(await ui(), `$("details").hidden`), true, "closed by itself");
    await send("go", { text: "http://plain.test" }).catch(() => {});
    await until("insecure", async () => (await state()).security === "insecure" || (await state()).view === "insecure");
    if ((await state()).view === "insecure") { await sleep(600); await clickText("Continue anyway"); await until("shown", async () => (await state()).security === "insecure"); }
    await click("#security");
    await until("warning", async () => run(await ui(), `$("details").classList.contains("insecure") && $("details-title").textContent === "Your connection to plain.test isn't secure" && !$("details-list").children.length`));
    await click("#details-done");
    await until("closed", async () => run(await ui(), `$("details").hidden`));
    await go(base, "Home");
  });
  const setPinned = async on => { const [t] = (await state()).tabs; if (t.pinned !== on) await send("tab_action", { id: t.id, action: "pin" }); await until("pin", async () => (await state()).tabs[0].pinned === on); };
  await test("a dragged tab follows the mouse and the others make room", async () => {
    await go(base, "Home"); await setPinned(false); await send("new_tab"); await send("new_tab");
    await until("three", async () => (await state()).tabs.length === 3); await still();
    const ids = (await state()).tabs.map(t => t.id), m = await middles(), step = m[1][0] - m[0][0];
    await mouse("mousePressed", m[0][0], m[0][1]);
    for (const part of [0.1, 0.4, 0.8, 1.1]) await mouse("mouseMoved", m[0][0] + step * part, m[0][1]);
    await sleep(350);
    const now = await middles();
    same(Math.abs(now[0][0] - m[0][0] - step * 1.1) < 2, true, "follows the mouse");
    same(Math.abs(now[1][0] - m[0][0]) < 2, true, "neighbor made room");
    same((await state()).tabs.map(t => t.id), ids, "nothing moved for good yet");
    await mouse("mouseReleased", m[0][0] + step * 1.1, m[0][1]);
    await until("new order", async () => (await state()).tabs.map(t => t.id).join() === [ids[1], ids[0], ids[2]].join());
    await still();
    same(await run(await ui(), `[...document.querySelectorAll(".tab")].every(t => !t.style.transform)`), true, "at rest");
    // The page shows the new order by itself, before the program has answered.
    await until("the dragged tab is in front", async () => (await state()).active === ids[0]);
  });
  await test("tab animations stay cheap, and carry on smoothly when interrupted", async () => {
    const start = (await state()).tabs.length;
    for (let i = 0; i < 12; i++) await send("new_tab");
    await until("many", async () => (await state()).tabs.length === start + 12); await still();
    const t = await ui(), work = async () => Object.fromEntries((await cdp(t, "Performance.getMetrics")).result.metrics.map(m => [m.name, m.value]));
    await cdp(t, "Performance.enable");
    const a = await work();
    await send("close_tab", { id: (await state()).tabs[2].id });
    const used = await until("closing", async () => run(t, `(k => k.length && k)($("tabs").getAnimations({ subtree: true }).filter(a => !a.animationName && !a.transitionProperty).flatMap(a => a.effect.getKeyframes()).flatMap(Object.keys))`));
    await still(); const b = await work();
    if (process.argv.includes("--measure")) console.log(`      closing one of ${start + 12} tabs: ${b.LayoutCount - a.LayoutCount} layouts, ${((b.LayoutDuration - a.LayoutDuration + b.RecalcStyleDuration - a.RecalcStyleDuration) * 1000).toFixed(1)} ms`);
    same([...new Set(used)].filter(k => !["transform", "opacity", "offset", "computedOffset", "easing", "composite"].includes(k)), [], "only moves and fades");
    // Close two tabs, the second one halfway through the first slide: the last tab must not jump.
    const [was, is, follows] = await run(t, `(() => {
      const left = () => [...document.querySelectorAll(".tab:not(.closing)")].at(-1).getBoundingClientRect().left;
      state.tabs.splice(1, 1); showTabs();
      for (const a of $("tabs").getAnimations({ subtree: true })) { a.pause(); a.currentTime = 40; }
      const was = left(); state.tabs.splice(1, 1); showTabs(); const is = left();
      // Take hold of a tab that is still sliding.
      const last = [...document.querySelectorAll(".tab:not(.closing)")].at(-1), r = last.getBoundingClientRect();
      const mouse = (type, x) => last.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, buttons: 1, clientX: x, clientY: r.top + 9 }));
      last.setPointerCapture = () => {};
      mouse("pointerdown", r.left + 30); mouse("pointermove", r.left + 10);
      const follows = last.getBoundingClientRect().left - r.left; mouse("pointerup", r.left + 10);
      for (const a of $("tabs").getAnimations({ subtree: true })) a.play();
      return [was, is, follows];
    })()`);
    same(Math.abs(was - is) < 1, true, `no jump (${was} to ${is})`);
    same(Math.abs(follows + 20) < 1, true, `follows the mouse at once (moved ${follows} of -20)`);
    const keep = (await state()).active;
    await send("new_tab"); await sleep(200);
    await send("tab_action", { id: (await state()).tabs[0].id, action: "close_others" });
    await until("back to one", async () => (await state()).tabs.length === 1);
    for (let i = 1; i < start; i++) await send("new_tab");
    await until("as before", async () => (await state()).tabs.length === start); await still();
    await send("select_tab", { id: (await state()).tabs[Math.min(1, start - 1)].id }); await go(base, "Home");
  });
  await test("a tab pulled out of the row gets its own window without reloading", async () => {
    const { tabs, active } = await state();
    await run(await site(base), "window.mark = 7");
    const old = (await uis()).map(t => t.id), m = (await middles())[tabs.findIndex(t => t.id === active)];
    await mouse("mousePressed", m[0], m[1]);
    for (const y of [10, 40, 120]) await mouse("mouseMoved", m[0], m[1] + y);
    const added = await until("window", async () => (await uis()).find(t => !old.includes(t.id)));
    await until("tab in it", async () => run(added, `state?.tabs.length === 1 && state.tabs[0].id === ${active} && state.tabs[0].title === "Home"`));
    const left = (await uis()).find(t => old.includes(t.id));
    await cdp(left, "Input.dispatchMouseEvent", { type: "mouseReleased", x: m[0], y: m[1] + 120, button: "left", buttons: 0 });
    same(await run(left, "state.tabs.length"), 2, "tabs left behind");
    same(await run(await site(base), "window.mark"), 7, "page not reloaded");
    await run(added, 'send("shortcut", { name: "close_window" })').catch(() => {});
    await until("closed", async () => (await uis()).length === 1);
    await send("close_tab", { id: (await state()).active }); await until("one", async () => (await state()).tabs.length === 1); await still();
    await go(base, "Home"); await setPinned(true); // as the earlier tests left it
  });
  await test("a tab carried over another window's row shows its place, and goes there when let go", async () => {
    const carry = (what, x = 0, y = 0) => same(execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "carry.ps1"), "-ProcessId", child.pid, "-What", what, "-X", Math.round(x), "-Y", Math.round(y)]).toString().trim(), "done", what);
    for (let i = (await state()).tabs.length; i < 3; i++) await send("new_tab");
    await until("three", async () => (await state()).tabs.length === 3); await still();
    const { tabs, active } = await state(), dpr = await run(await ui(), "devicePixelRatio");
    const old = (await uis()).map(t => t.id), m = (await middles())[2];
    await send("select_tab", { id: tabs[2].id }); await send("tear_tab", { id: tabs[2].id, x: 60, y: 20 });
    const added = await until("window", async () => (await uis()).find(t => !old.includes(t.id)));
    await until("tab in it", async () => run(added, "state?.tabs.length === 1"));
    front = (await uis()).findIndex(t => old.includes(t.id));
    const ghost = async () => run(await ui(), `document.querySelector("#incoming")?.textContent ?? null`);
    carry("move", m[0] * dpr, 300); await sleep(300); same(await ghost(), null, "place shown far from the row");
    const between = await run(await ui(), `(r => r.left + 5)(document.querySelectorAll(".tab")[1].getBoundingClientRect())`);
    carry("move", between * dpr, 55 * dpr); // a little below the row is close enough
    await until("place shown", async () => await ghost() !== null);
    carry("move", between * dpr, 300); await until("place gone", async () => await ghost() === null);
    carry("move", between * dpr, 20 * dpr); await until("place shown again", async () => await ghost() !== null);
    carry("drop");
    await until("one window", async () => (await uis()).length === old.length); front = 0;
    await until("in its place", async () => (await state()).tabs.map(t => t.id).join() === [tabs[0], tabs[2], tabs[1]].map(t => t.id).join());
    same([await ghost(), (await state()).active], [null, tabs[2].id], "afterwards");
    for (const t of tabs.slice(1)) await send("close_tab", { id: t.id });
    await until("one tab", async () => (await state()).tabs.length === 1); await still();
  });
  await test("full screen, reload and new windows work", async () => {
    await send("shortcut", { name: "full_screen" });
    await until("full screen", async () => (await state()).fullscreen);
    await send("shortcut", { name: "focus_address" });
    await until("toolbar back", async () => !(await state()).fullscreen);
    await run(await site(base), "window.mark = 1");
    await send("shortcut", { name: "hard_reload" });
    await until("reloaded", async () => run(await site(base), "window.mark === undefined && document.title === 'Home'"));
    await send("go", { text: base + "/second", new_tab: true });
    await until("opened in a new tab", async () => { const s = await state(); return s.tabs.length === 2 && s.tabs[1].title === "Second"; });
    const before = (await uis()).map(t => t.id);
    await send("shortcut", { name: "new_window" });
    const added = await until("second window", async () => (await uis()).find(t => !before.includes(t.id)));
    await until("empty tab", async () => run(added, 'state?.tabs.length === 1 && state.view === "start"'));
    await run(added, 'send("shortcut", { name: "close_window" })').catch(() => {});
    await until("closed", async () => (await uis()).length === 1);
  });
  await test("focus mode keeps one tab and opens nothing else", async () => {
    for (let i = (await state()).tabs.length; i < 3; i++) await send("new_tab");
    await until("tabs", async () => (await state()).tabs.length >= 3);
    await send("select_tab", { id: (await state()).tabs[1].id });
    await go(base, "Home");
    const all = (await state()).tabs.map(t => t.id), kept = (await state()).active, windows = (await uis()).length;
    await send("shortcut", { name: "focus_mode" });
    await until("focus mode", async () => (await state()).focus);
    same((await state()).tabs.map(t => t.id), [kept], "tabs in the row");
    same(await run(await ui(), `[$("new-tab").hidden, $("leave-focus").hidden]`), [true, false], "buttons");
    for (const name of ["new_tab", "reopen_tab", "next_tab", "previous_tab", "last_tab", "new_window", "private_window"]) await send("shortcut", { name });
    await send("new_tab");
    await send("select_tab", { id: all.find(id => id !== kept) });
    await send("tab_action", { id: kept, action: "duplicate" });
    await send("go", { text: base + "/second", new_tab: true });
    same(await run(await site(base + "/"), `window.open("/second") === null`, { userGesture: true }), true, "the page's own new tab");
    await run(await site(base + "/"), `void window.open("/second")`);
    await until("says so", async () => run(await ui(), `$("leave-focus").classList.contains("refused")`));
    await sleep(500);
    let s = await state();
    same([s.focus, s.active, s.address, s.tabs.length, s.prompt, (await uis()).length], [true, kept, base + "/", 1, null, windows], "nothing opened");
    await go(base + "/second", "Second"); // the tab itself still works
    await click("#leave-focus");
    await until("tabs back", async () => (await state()).tabs.length > 1);
    s = await state();
    same([s.focus, s.tabs.map(t => t.id), s.active], [false, all, kept], "as it was");
    await send("shortcut", { name: "focus_mode" });
    await until("focus mode again", async () => (await state()).focus);
    await send("shortcut", { name: "close_tab" });
    await until("closing the tab ends it", async () => { const s = await state(); return !s.focus && s.tabs.length === all.length - 1 && s.active !== kept; });
    await send("tab_action", { id: (await state()).tabs[0].id, action: "close_others" });
    await until("one tab", async () => (await state()).tabs.length === 1);
    await go(base, "Home");
    await send("go", { text: base + "/second", new_tab: true });
    await until("two tabs", async () => { const s = await state(); return s.tabs.length === 2 && s.tabs[1].title === "Second"; });
  });
  part = 3;
  const menuAt = async () => { await click("#menu"); return popupOpen("Focus on this tab"); };
  await test("the menu is drawn by Dust, and choosing in it works", async () => {
    await go(base + "/", "Home");
    const text = await menuAt();
    for (const part of ["New tab", "New window", "Private", "Search tabs", "Add bookmark", "Print", "Zoom", "100%", "History", "Settings"]) if (!text.includes(part)) throw new Error(part + " missing");
    const size = await run(await popup(), "(r => [innerWidth >= r.width, r.width > 200, r.height > 300])(document.getElementById('root').getBoundingClientRect())");
    same(size, [true, true, true], "size");
    await run(await popup(), `document.querySelector('[title^="Zoom in"]').click()`);
    await popupOpen("110%");
    await run(await popup(), `document.querySelector('[title^="Actual size"]').click()`);
    await popupOpen("100%");
    await popupKey("Escape", 27); await popupGone();
    await send("shortcut", { name: "menu" }); await popupOpen("New tab"); await pick("History"); await popupGone();
    await until("history", async () => (await state()).view === "history");
    await send("close_view");
  });
  await test("the menu works with the arrow keys and first letters", async () => {
    await menuAt();
    const at = async () => run(await popup(), "document.activeElement.innerText.split('\\n').find(l => /[a-z]/i.test(l))?.trim()");
    await popupKey("ArrowDown", 40); same(await at(), "New tab", "first");
    await popupKey("ArrowUp", 38); same(await at(), "Full screen", "last");
    await popupKey("Home", 36); await popupKey("d", 68); same(await at(), "Downloads", "letter");
    await popupKey("Escape", 27); await popupGone();
  });
  await test("the menus of tabs and pages look the same, and act", async () => {
    await go(base + "/link", "Link");
    const s = await state(), n = s.tabs.length;
    await send("tab_menu", { id: s.active, x: 50, y: 30 });
    await popupOpen("Duplicate"); await pick("Pin");
    await until("pinned", async () => (await state()).tabs.find(t => t.id === s.active).pinned);
    await send("tab_menu", { id: s.active, x: 50, y: 30 }); await popupOpen("Unpin"); await pick("Unpin");
    const right = async () => { for (const type of ["mousePressed", "mouseReleased"]) await cdp(await site("/link"), "Input.dispatchMouseEvent", { type, x: 100, y: 100, button: "right", clickCount: 1 }); };
    await right();
    const text = await popupOpen("Open link in new tab");
    if (/new window/i.test(text) || !text.includes("Inspect")) throw new Error(text);
    await pick("Open link in new tab"); await popupGone();
    await until("link opened", async () => (await state()).tabs.length === n + 1);
    await send("close_tab", { id: (await state()).tabs.find(t => !s.tabs.some(o => o.id === t.id)).id });
    await send("shortcut", { name: "focus_mode" }); await until("focused", async () => (await state()).focus);
    await send("select_tab", { id: s.active });
    await right(); same((await popupOpen("Copy link")).includes("Open link"), false, "opening in focus mode");
    await popupKey("Escape", 27); await popupGone();
    await click("#menu"); same(/New tab|New window|Search tabs/.test(await popupOpen("Leave focus mode")), false, "opening in the menu");
    await pick("Leave focus mode"); await until("left", async () => !(await state()).focus);
  });
  await test("a question waits, and only a clear yes means yes", async () => {
    await go(base + "/", "Home");
    send("clear_data"); await popupOpen("signed out"); await sleep(500);
    same(await run(await popup(), "document.activeElement.textContent"), "Cancel", "chosen first");
    await popupKey("Escape", 27); await popupGone();
    await menuAt(); await pick("History"); await until("history", async () => (await state()).view === "history");
    const rows = () => ui().then(u => run(u, "document.querySelectorAll('#list .row').length"));
    const had = await until("rows", rows);
    clickText("Clear history"); await popupOpen("undone"); await sleep(500); await pick("Cancel"); await popupGone();
    same(await rows(), had, "kept");
    clickText("Clear history"); await popupOpen("undone"); await sleep(500); await pick("Clear history"); await popupGone();
    await until("cleared", async () => await rows() === 0);
    await send("close_view");
  });
  await test("typing offers open tabs, favorites and visited pages", async () => {
    await go(base + "/evil-title", '<img src=x onerror="document.title=\'HACKED\'">');
    await go(base + "/second", "Second");
    await send("shortcut", { name: "new_tab" });
    await until("new tab", async () => (await state()).view === "start");
    const n = (await state()).tabs.length;
    await type("#address", "secon");
    const text = await popupOpen("Second");
    if (!text.includes("Search Google") || !text.includes("Switch to tab")) throw new Error(text);
    await until("fills", async () => run(await ui(), "offered.fills.length > 1"));
    await uiKey("#address", "ArrowDown");
    same(await run(await ui(), "$('address').value"), base + "/second", "filled in");
    await until("marked", async () => run(await popup(), "[...document.querySelectorAll('.row')].findIndex(r => r.classList.contains('marked')) === 1"));
    await uiKey("#address", "Enter"); await popupGone();
    await until("switched", async () => { const s = await state(); return s.tabs.length === n && s.tabs.find(t => t.id === s.active).title === "Second"; });
    await type("#address", "onerror"); await popupOpen("<img");
    same(await run(await popup(), "[!!document.querySelector('img[src=x]'), document.title]"), [false, "Dust menu"], "title as text");
    await uiKey("#address", "Escape"); await popupGone();
    await type("#address", "zzz"); await popupOpen("zzz"); await type("#address", ""); await popupGone();
  });
  await test("private windows offer no visited pages", async () => {
    const old = (await uis()).map(t => t.id);
    await send("shortcut", { name: "private_window" });
    const added = await until("private window", async () => (await uis()).find(t => !old.includes(t.id)));
    await until("ready", async () => run(added, "!!state?.private"));
    front = (await uis()).findIndex(t => t.id === added.id);
    await type("#address", "second");
    const text = await popupOpen("second"); await popupKey("Escape", 27); await popupGone();
    await send("shortcut", { name: "close_window" }); front = 0;
    await until("closed", async () => (await uis()).length === old.length);
    same(text.includes(base), false, "visited page or open tab shown");
  });
  await test("tab search finds a tab and goes to it", async () => {
    await send("shortcut", { name: "search_tabs" });
    await popupOpen("This tab");
    const wanted = (await state()).tabs.find(t => t.id !== undefined && t.title === "New tab");
    await run(await popup(), `(b => { b.value = "new"; b.dispatchEvent(new Event("input")); })(document.querySelector("input"))`);
    same(await run(await popup(), "document.querySelectorAll('.row').length"), (await state()).tabs.filter(t => /new/i.test(t.title)).length, "found");
    await popupKey("Enter", 13); await popupGone();
    await until("there", async () => (await state()).active === wanted.id);
    await send("close_tab", { id: wanted.id });
  });
  await test("the reader view shows an article as plain text", async () => {
    await go(base + "/", "Home"); same((await state()).readable, false, "offered for a short page");
    await go(base + "/article", "Story");
    await until("offered", async () => (await state()).readable);
    await click("#reader"); await until("reader", async () => (await state()).view === "reader");
    const text = await until("text", async () => run(await ui(), "document.getElementById('article').innerText"));
    if (/Menu words|Footer words/.test(text) || !/First part[^]*Fourth part[^]*<b>Later<\/b>[^]*Someone said it[^]*let x = 1/.test(text) || !text.includes("A. Writer")) throw new Error(text);
    same((await state()).address, base + "/article", "address");
    await send("shortcut", { name: "reader" }); await until("left", async () => (await state()).view === "web");
    await send("shortcut", { name: "reader" }); await until("again", async () => (await state()).view === "reader");
    await go(base + "/second", "Second");
  });
  part = 2;
  await test("every shortcut is listed under F1", async () => {
    await send("shortcut", { name: "help" });
    await until("list", async () => run(await ui(), `document.querySelectorAll(".keys dt").length > 35`));
    await send("close_view");
  });
  await test("settings are saved", async () => {
    await send("set_theme", { theme: "Dark" });
    await send("set_search", { name: "Bing" });
    await until("settings", async () => { const s = await state(); return s.dark && s.settings.engine === "Bing"; });
    await send("set_search", { name: "Made up" });
    same((await state()).settings.engine, "Bing", "engine");
  });
  let before;
  await test("tabs come back after a restart", async () => {
    before = (await state()).tabs.map(t => t.title);
    same((await state()).tabs[0].pinned, true, "pinned before");
    await stop();
    await launch();
    await until("tabs", async () => (await state()).tabs.length === before.length);
    same((await state()).dark, true, "theme kept");
    same((await state()).tabs[0].pinned, true, "pinned after");
  });
  part = 3;
  if (!wantedPart || wantedPart === part) {
    await stop();
    process.env.BROWSER_TEST_SLEEP_MS = "1500";
    await launch();
  }
  await test("unused tabs sleep, pinned ones do not, and they wake when opened", async () => {
    await go(base + "/busy", "Busy"); const busy = (await state()).active;
    await send("shortcut", { name: "new_tab" }); await go(base + "/box", "Box"); const box = (await state()).active;
    await send("tab_menu", { id: box, x: 20, y: 20 }); await popupOpen("Pin"); await pick("Pin");
    await send("shortcut", { name: "new_tab" });
    const tab = async id => (await state()).tabs.find(t => t.id === id);
    await until("asleep", async () => (await tab(busy)).asleep, 12000);
    await sleep(800); same((await tab(box)).asleep, false, "pinned");
    await send("select_tab", { id: busy }); await until("awake", async () => !(await tab(busy)).asleep);
    const n = await until("running", async () => run(await site("/busy"), "n")); await sleep(300);
    same(await run(await site("/busy"), "n") > n, true, "carries on");
  });
  part = 4;
  const css = async (selector, what) => run(await ui(), `getComputedStyle(document.querySelector(${JSON.stringify(selector)}))[${JSON.stringify(what)}]`);
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const setLook = async change => run(await ui(), `setLook(look => { ${change} })`);
  const panel = async name => { if ((await state()).panel !== name) await send("panel", { name }); await until("panel " + name, async () => (await state()).panel === name); };
  await test("a colour changes the whole browser, menus too, and private windows keep theirs", async () => {
    const before = await css("#strip", "backgroundColor");
    await setLook(`look.style.color = "#c7403c"`);
    const red = await until("other colour", async () => { const c = await css("#strip", "backgroundColor"); return c !== before && c; });
    await click("#menu"); await popupOpen("New tab");
    const [bar, menu] = [await css("#chrome", "backgroundColor"), await run(await popup(), "getComputedStyle(document.body).backgroundColor")];
    same(menu, bar, "menu colour"); await popupKey("Escape", 27); await popupGone();
    const known = (await uis()).map(t => t.id);
    await send("shortcut", { name: "private_window" });
    const other = await until("private window", async () => { const t = (await uis()).find(t => !known.includes(t.id)); return t && await run(t, "!!state") && t; });
    same(await run(other, `getComputedStyle(document.querySelector("#strip")).backgroundColor`), "rgb(23, 19, 42)", "private");
    await run(other, `send("close")`).catch(() => {}); await until("closed", async () => (await uis()).length === known.length);
    await setLook(`look.style.color = null`);
    await until("back", async () => (await css("#strip", "backgroundColor")) === before);
    if (red === before) throw new Error("no change");
  });
  await test("the Customize panel sets every part, and a theme can be saved and used again", async () => {
    await send("set_theme", { theme: "Light" });
    await until("light controls", async () => (await css("html", "colorScheme")) === "light");
    await panel("customize");
    await run(await ui(), `(i => { i.value = "#204060"; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); })(document.querySelector('[data-part="strip"]'))`);
    await until("tab row", async () => (await css("#strip", "backgroundColor")) === "rgb(32, 64, 96)");
    await until("readable names", async () => { const c = (await css("#new-tab", "color")).match(/\d+/g); return Number(c[0]) > 120; });
    await run(await ui(), `$("theme-name").value = "Mine"; $("save-theme").click()`);
    await seen("saved", `state.look.saved.length === 1`);
    await clickText("Back to Dust's own look");
    await until("normal", async () => (await css("#strip", "backgroundColor")) === "rgb(231, 228, 224)");
    await run(await ui(), `document.querySelector('[data-theme="Mine"]').click()`);
    await until("used again", async () => (await css("#strip", "backgroundColor")) === "rgb(32, 64, 96)");
    await stop(); await launch();
    await until("kept", async () => (await css("#strip", "backgroundColor")) === "rgb(32, 64, 96)");
    await setLook(`look.style.light = {}; look.saved = []`);
  });
  await test("a panel opens beside the website, which gets narrower and stays usable", async () => {
    await go(base + "/link", "Link");
    const wide = await run(await site("/link"), "innerWidth");
    await panel("history");
    const narrow = await until("narrower", async () => { const n = await run(await site("/link"), "innerWidth"); return n < wide && n; });
    const width = await run(await ui(), `$("panel").offsetWidth`);
    if (Math.abs(wide - narrow - width) > 2) throw new Error(`${wide} - ${narrow} is not ${width}`);
    await seen("the page in the list", `[...document.querySelectorAll("#panel .row")].some(r => r.textContent.includes("Link"))`);
    await click("#panel-close");
    await until("wide again", async () => (await run(await site("/link"), "innerWidth")) === wide);
  });
  await test("every button of the toolbar does its work, and can be taken away", async () => {
    await go(base, "Home");
    for (const name of ["extensions", "private", "history", "copy_link", "devtools", "media", "downloads", "profile"]) await seen(name, `!!document.querySelector('#buttons [data-button="${name}"]')`);
    await click('[data-button="copy_link"]');
    await until("said so", async () => (await state()).notice === "Link copied.");
    await click('[data-button="history"]'); await until("history", async () => (await state()).panel === "history");
    await click('[data-button="history"]'); await until("closed", async () => (await state()).panel === null);
    await click('[data-button="media"]'); await until("media", async () => (await state()).panel === "media");
    const known = (await uis()).length;
    await click('[data-button="private"]'); await until("private window", async () => (await uis()).length === known + 1);
    for (const t of await uis()) if (await until("its state", async () => (await run(t, "state && [state.private]"))).then(s => s[0])) await run(t, `send("close")`).catch(() => {});
    await until("closed", async () => (await uis()).length === known);
    await panel("customize");
    await run(await ui(), `document.querySelector('[data-toggle="devtools"]').click()`);
    await seen("gone", `!document.querySelector('#buttons [data-button="devtools"]')`);
    await run(await ui(), `document.querySelector('[data-toggle="devtools"]').click()`);
    await seen("back", `!!document.querySelector('#buttons [data-button="devtools"]')`);
    await send("panel", { name: null });
  });
  await test("bookmarks have a bar, can be renamed and open in a new tab", async () => {
    await go(base, "Home");
    await send("shortcut", { name: "favorite" });
    await seen("in the bar", `document.querySelector("#bookmarks button")?.textContent.includes("Home")`);
    await send("rename_favorite", { url: base + "/", title: "<i>Mine</i>" });
    await seen("renamed", `document.querySelector("#bookmarks button .name").textContent === "<i>Mine</i>"`);
    const n = (await state()).tabs.length;
    await run(await ui(), `document.querySelector("#bookmarks button").dispatchEvent(new MouseEvent("auxclick", { button: 1, bubbles: true }))`);
    await until("behind", async () => (await state()).tabs.length === n + 1);
    await setLook("look.bookmarks_bar = false"); await seen("hidden", `$("bookmarks").hidden`);
    await setLook("look.bookmarks_bar = true"); await seen("shown", `!$("bookmarks").hidden`);
    await run(await ui(), `document.querySelector("#bookmarks button").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))`);
    await popupOpen("Open in new tab"); await pick("Remove"); await popupGone();
    await seen("removed", `$("bookmarks").hidden`);
    await send("tab_action", { id: (await state()).active, action: "close_others" });
  });
  await test("the downloads page keeps its list, and finds, removes and clears", async () => {
    const [a, b] = [`seven-${stamp}.txt`, `seven-${stamp}.zip`];
    for (const name of [a, b]) { await send("go", { text: `${base}/file/${name}` }); await until(name, async () => (await state()).downloads.find(d => d.name === name && d.done)); }
    await stop(); await launch();
    await send("show_downloads");
    const cards = async () => run(await ui(), `[...document.querySelectorAll("#files .file")].filter(f => !f.hidden).map(f => f.querySelector(".name").textContent)`);
    await until("both", async () => { const c = await cards(); return c.includes(a) && c.includes(b); });
    await run(await ui(), `(i => { i.value = ".zip"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("#file-search"))`);
    await until("found", async () => JSON.stringify(await cards()) === JSON.stringify([b]));
    fs.rmSync(path.join(downloads, b));
    await run(await ui(), `(i => { i.value = ""; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("#file-search"))`);
    await send("close_view"); await send("show_downloads");
    await seen("noticed as gone", `[...document.querySelectorAll("#files .file")].find(f => f.textContent.includes(${JSON.stringify(b)})).textContent.includes("Moved or deleted")`);
    const id = (await state()).log.find(d => d.name === a).id;
    await send("download_remove", { id });
    await until("removed", async () => !(await cards()).includes(a));
    same(fs.existsSync(path.join(downloads, a)), true, "the file itself stays");
    await send("downloads_clear"); await until("empty", async () => (await cards()).length === 0);
    await send("close_view");
  });
  await test("a download can be paused and continued", async () => {
    await send("go", { text: base + "/slow-file" });
    const slow = async () => (await state()).downloads.find(d => d.name.startsWith("slow-"));
    await until("started", async () => (await slow())?.active);
    await send("download_pause", { id: (await slow()).id });
    await until("paused", async () => { const d = await slow(); return d.paused && d.active; });
    await send("download_cancel", { id: (await slow()).id });
    await until("canceled", async () => !(await slow()).active);
  });
  part = 5;
  await test("tabs form a group that folds, renames, moves together and comes back", async () => {
    await go(base, "Home");
    for (const [p, t] of [["/second", "Second"], ["/box", "Box"], ["/link", "Link"]]) { await send("go", { text: base + p, new_tab: true }); await until(t, async () => { const s = await state(); return s.tabs.find(x => x.id === s.active).title === t && !s.loading; }); }
    const order = async () => (await state()).tabs.map(t => t.title[0] + (t.group ? "*" : "")).join("");
    const id = async title => (await state()).tabs.find(t => t.title === title).id;
    await send("tab_menu", { id: await id("Second"), x: 50, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group");
    await popupOpen("Ungroup");
    const [g] = (await state()).groups;
    await run(await popup(), `(i => { i.value = "Work"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("input")); document.querySelector('[data-color="green"]').click()`);
    await until("named", async () => { const [x] = (await state()).groups; return x.name === "Work" && x.color === "green"; });
    await popupKey("Escape", 27); await popupGone();
    await send("tab_menu", { id: await id("Link"), x: 50, y: 30 }); await popupOpen("Add to Work"); await pick("Add to Work"); await popupGone();
    await until("side by side", async () => (await order()) === "HS*L*B");
    await send("move_tab", { id: await id("Box"), to: 2 }); await until("dropped inside", async () => (await order()) === "HS*B*L*");
    await send("move_tab", { id: await id("Box"), to: 0 }); await until("pulled out", async () => (await order()) === "BHS*L*");
    await send("select_tab", { id: await id("Link") });
    await run(await ui(), `document.querySelector(".chip:not([hidden])").click()`);
    await until("folded, and a tab outside it shows", async () => { const s = await state(); return s.groups[0].folded && !s.tabs.find(t => t.id === s.active).group; });
    await sleep(300); same((await middles()).filter(m => m[2] > 1).length, 3, "tabs and the name that take room");
    await stop(); await launch();
    // Tabs that were not opened yet have no title.
    await until("back", async () => { const s = await state(); return s.tabs.map(t => t.group ? "*" : ".").join("") === "..**" && s.groups[0].folded && s.groups[0].name === "Work"; });
    await send("select_tab", { id: (await state()).tabs[2].id }); await until("unfolds for its tab", async () => !(await state()).groups[0].folded);
    await send("group_menu", { group: (await state()).groups[0].id, x: 50, y: 30 }); await popupOpen("Close group"); await pick("Close group"); await popupGone();
    await until("closed", async () => { const s = await state(); return s.tabs.length === 2 && !s.groups.length; });
    if (!g) throw new Error("no group");
  });
  await test("a dragged tab joins the group it is dropped into", async () => {
    await send("go", { text: base + "/second", new_tab: true }); await send("go", { text: base + "/link", new_tab: true });
    await until("four", async () => { const s = await state(); return s.tabs.length === 4 && s.tabs[3].title === "Link"; });
    const [a, , c, d] = (await state()).tabs;
    await send("tab_menu", { id: c.id, x: 50, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group"); await popupOpen("Ungroup"); await popupKey("Escape", 27); await popupGone();
    await send("tab_menu", { id: d.id, x: 50, y: 30 }); await popupOpen("Add to"); await pick("Add to Group"); await popupGone();
    await until("grouped", async () => (await state()).tabs.filter(t => t.group).length === 2);
    await still();
    const m = await middles(), y = m[0][1] + 6;
    await mouse("mousePressed", m[0][0], y);
    for (let i = 1; i <= 8; i++) await mouse("mouseMoved", m[0][0] + (m[2][0] + 20 - m[0][0]) * i / 8, y);
    await mouse("mouseReleased", m[2][0] + 20, y);
    await until("joined", async () => (await state()).tabs.find(t => t.id === a.id).group);
    await send("tab_action", { id: a.id, action: "close_others" });
    await until("one", async () => (await state()).tabs.length === 1);
  });
  await test("music in any tab can be controlled from the panel", async () => {
    await go(base + "/player", "Player");
    const page = async () => site("/player");
    await run(await page(), "document.getElementById('a').play()", { userGesture: true });
    await until("sound", async () => (await state()).tabs.some(t => t.playing), 12000);
    await send("shortcut", { name: "new_tab" });
    await panel("media");
    await seen("its name as text", `document.querySelector("#panel .media .name")?.textContent === "A <b>song</b>"`);
    await click('#panel .media [data-act="toggle"]');
    await until("paused", async () => run(await page(), "document.getElementById('a').paused"));
    await seen("shown", `document.querySelector('#panel .media [data-act="toggle"]').ariaLabel === "Play"`);
    await click('#panel .media [data-act="toggle"]');
    await until("playing", async () => !(await run(await page(), "document.getElementById('a').paused")));
    await run(await ui(), `(i => { i.value = 30; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector('#panel .media [data-act="volume"]'))`);
    await until("quieter", async () => Math.abs((await run(await page(), "document.getElementById('a').volume")) - 0.3) < 0.01);
    await send("panel", { name: null });
    await send("tab_action", { id: (await state()).active, action: "close_others" });
  });
  await test("passwords and autofill can be switched off and forgotten", async () => {
    same([(await state()).settings.passwords, (await state()).settings.autofill], [true, true], "at first");
    await send("set_passwords", { on: false }); await until("off", async () => !(await state()).settings.passwords);
    await send("set_passwords", { on: true });
    send("forget_passwords"); await popupOpen("saved passwords"); await sleep(500); await pick("Delete passwords");
    await until("done", async () => (await state()).notice.includes("deleted"));
  });
  await test("an extension is asked about, runs, can be switched off and removed", async () => {
    const own = path.join(dir, "my-extension"); fs.mkdirSync(own);
    fs.writeFileSync(path.join(own, "manifest.json"), JSON.stringify({ manifest_version: 3, name: "Test <i>ext</i>", version: "1.0", content_scripts: [{ matches: ["http://127.0.0.1/*"], js: ["c.js"] }], options_page: "o.html" }));
    fs.writeFileSync(path.join(own, "c.js"), "document.documentElement.dataset.extension = 'here'"); fs.writeFileSync(path.join(own, "o.html"), "<title>Options</title>options");
    const zip = path.join(dir, "ext.zip");
    execFileSync("C:/Windows/System32/tar.exe", ["-a", "-cf", zip, "-C", own, "manifest.json", "c.js", "o.html"]);
    await send("show_view", { name: "extensions" });
    await until("page", async () => (await state()).view === "extensions");
    await stop(); process.env.BROWSER_TEST_PICK = zip; await launch(); await go(base, "Home");
    send("extension_add", { folder: false }); const text = await popupOpen("Test <i>ext</i>");
    if (!text.includes("http://127.0.0.1/*")) throw new Error(text);
    await sleep(500); await pick("Add extension");
    const e = await until("listed", async () => (await state()).extensions[0]);
    const runs = async () => { await go(base + "/second", "Second"); await go(base, "Home"); return run(await site(base + "/"), "document.documentElement.dataset.extension ?? null"); };
    await until("runs", async () => (await runs()) === "here");
    await stop(); await launch(); await go(base, "Home"); await until("still runs after a restart", async () => (await runs()) === "here");
    await send("extension_on", { id: e.id, on: false }); await until("off", async () => (await runs()) === null);
    await send("extension_on", { id: e.id, on: true }); await until("on", async () => (await runs()) === "here");
    await send("extension_open", { id: e.id, page: "options" });
    await until("its options", async () => { const s = await state(); return s.tabs.find(t => t.id === s.active).title === "Options"; });
    await run(await site(base + "/").then(t => t), `location.href = "chrome-extension://${e.id}/o.html"; 0`).catch(() => {});
    await send("close_tab", { id: (await state()).active });
    send("extension_remove", { id: e.id }); await popupOpen("Remove"); await sleep(500); await pick("Remove");
    await until("gone", async () => !(await state()).extensions.length && (await runs()) === null);
    same(fs.readdirSync(path.join(dir, "Extensions")), [], "its files");
  });
  await test("a profile has its own things, and is deleted only when closed", async () => {
    await go(base, "Home"); await send("shortcut", { name: "favorite" }); await until("bookmark", async () => (await state()).favorite);
    await send("profile_add", { name: "Work", color: "green", open: false });
    const p = await until("listed", async () => (await state()).profiles.find(p => p.name === "Work"));
    await send("profile_open", { id: p.id });
    await until("its folder", () => fs.existsSync(path.join(dir, "Profiles", p.id, "Engine")), 15000);
    send("profile_delete", { id: p.id }); await popupOpen("Delete"); await sleep(500); await pick("Delete profile");
    await until("refused", async () => (await state()).notice.includes("open"));
    await stop(); await launch("--profile", p.id);
    const s = await state(); same([s.profile.name, s.favorites.length, s.profiles.length], ["Work", 0, 2], "the other profile");
    await stop(); await launch();
    same((await state()).favorites.length, 1, "bookmarks of the first");
    send("profile_delete", { id: p.id }); await popupOpen("Delete"); await sleep(500); await pick("Delete profile");
    await until("deleted", async () => (await state()).profiles.length === 1 && !fs.existsSync(path.join(dir, "Profiles", p.id)));
    await send("shortcut", { name: "favorite" });
  });
  await test("the homepage can show the person's own picture, and hide its parts", async () => {
    await send("shortcut", { name: "home" }); await until("start", async () => (await state()).view === "start");
    const dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGM4YSNCEmIY1TCqYfhqAACQMxgQN89sbgAAAABJRU5ErkJggg==";
    await send("set_background", { picture: dot });
    await seen("shown", `document.querySelector(".backdrop")?.naturalWidth === 16`);
    await send("set_background", { picture: "https://evil.test/x.png" }); await sleep(300);
    await seen("not replaced", `document.querySelector(".backdrop")?.src.startsWith("data:")`);
    await click(".customize"); await until("customize", async () => (await state()).panel === "customize"); await send("panel", { name: null });
    await setLook("look.clock = false"); await seen("no clock", `!document.querySelector(".clock")`);
    await setLook("look.clock = true; look.picture = false"); await seen("no picture", `!document.querySelector(".backdrop") && !!document.querySelector(".clock")`);
  });
  part = 6;
  const toolsPage = async () => (await targets()).find(t => t.url.startsWith("devtools://"));
  const inner = async (part, what) => run(await site(part), what);
  // Sizes alone say nothing about what covers what.
  const pageInFront = async part => {
    const [w, h, scale] = await inner(part, "[innerWidth, innerHeight, devicePixelRatio]");
    const front = execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "front.ps1"), "-ProcessId", child.pid, "-X", 60, "-Y", 300]).toString().trim();
    const [a, b] = front.split("x").map(Number);
    if (Math.abs(a - w * scale) > 3 || Math.abs(b - h * scale) > 3) throw new Error(`in front is ${front}, not the page of ${[w * scale, h * scale]}`);
  };
  await test("a page stays in front of the browser's own view next to a side panel and tools", async () => {
    for (const tab of [false, true]) {
      await send("go", { text: base + "/second", new_tab: tab }); await until("page", async () => { const s = await state(); return s.tabs.length === (tab ? 2 : 1) && s.view === "web" && !s.loading; });
      await send("panel", { name: "history" }); await until("panel", async () => (await state()).panel); await sleep(300);
      if (tab) await send("select_tab", { id: (await state()).tabs[0].id });
      await sleep(300); await pageInFront("/second"); await send("panel", { name: null });
    }
    await send("close_tab", { id: (await state()).tabs[1].id }); await until("one tab", async () => (await state()).tabs.length === 1);
    await send("shortcut", { name: "dev_tools" }); await until("tools", async () => (await state()).tools, 15000); await sleep(500); await pageInFront("/second");
    await send("tools_close"); await until("closed", async () => !(await state()).tools && !(await toolsPage()));
  });
  await test("developer tools open beside the page on its elements, change size and place, and close", async () => {
    await go(base + "/link", "Link");
    const wide = await inner("/link", "innerWidth"), tall = await inner("/link", "innerHeight");
    await click('[data-button="devtools"]');
    const t = await until("tools in the window", async () => (await state()).tools, 15000);
    same(t.side, "right", "side");
    const scale = await run(await ui(), "devicePixelRatio");
    await until("a narrower page", async () => Math.abs(await inner("/link", "innerWidth") + t.width / scale - wide) < 3);
    const tools = await until("their page", toolsPage, 15000);
    // Exactly as large as the room for them, so its own title bar is cut off and nothing of it is missing.
    const fits = async () => { const [w, h] = await run(tools, "[innerWidth, innerHeight]"), now = (await state()).tools; const want = now.side === "right" ? [now.width / scale - 5, now.height / scale - 32] : [now.width / scale, now.height / scale - 37]; if (Math.abs(w - want[0]) > 2 || Math.abs(h - want[1]) > 2) throw new Error(`${[w, h]} is not ${want}`); return true; };
    await until("fits", fits);
    const names = async () => run(tools, `(() => { const o = []; const w = n => { for (const c of n.children ?? []) { if (c.getAttribute?.("role") === "tab") o.push([c.innerText.trim(), c.ariaSelected]); w(c); if (c.shadowRoot) w(c.shadowRoot); } }; w(document); return o; })()`);
    let seen; const tabs = await until("its tabs", async () => { seen = await names(); if (!seen.some(t => t[0] === "Elements")) throw new Error(JSON.stringify([seen, await run(tools, "[innerWidth, document.readyState, document.body?.innerText.slice(0, 200)]")])); return seen; }, 15000);
    if (!tabs.some(t => t[0] === "Elements" && t[1] === "true") || !["Console", "Sources"].every(n => tabs.some(t => t[0] === n)) || tabs.some(t => t[0] === "Welcome")) throw new Error(JSON.stringify(tabs));
    await send("tools_size", { size: Math.round(420 * scale) }); await until("smaller", async () => Math.abs((await state()).tools.width - 420 * scale) < 3); await until("fits again", fits);
    await click("#tools-bottom"); await until("below", async () => (await state()).tools.side === "bottom" && await inner("/link", "innerWidth") === wide && await inner("/link", "innerHeight") < tall - 100); await until("fits below", fits);
    await click("#tools-right"); await until("beside", async () => (await state()).tools.side === "right");
    await send("panel", { name: "history" }); await until("next to a panel", async () => await run(await ui(), `Math.abs($("tools").getBoundingClientRect().right - $("panel").getBoundingClientRect().left) < 2`)); await send("panel", { name: null });
    await send("new_tab"); await until("only in their tab", async () => !(await state()).tools);
    await send("close_tab", { id: (await state()).active }); await until("back", async () => (await state()).tools);
    await click("#tools-close"); await until("closed", async () => !(await state()).tools && !(await toolsPage()) && await inner("/link", "innerWidth") === wide);
    await send("shortcut", { name: "dev_tools" }); await until("open again", async () => (await state()).tools, 15000);
    await send("shortcut", { name: "dev_tools" }); await until("closed again", async () => !(await state()).tools && !(await toolsPage()));
  });
  await test("developer tools are never empty, however often they open", async () => {
    await go(base + "/link", "Link");
    for (let i = 0; i < 8; i++) {
      await send("shortcut", { name: "dev_tools" }); const t = await until("their page", toolsPage, 15000);
      const drawn = when => until(`drawn ${when}, time ${i + 1}`, async () => run(t, "document.visibilityState === 'visible' && !!document.querySelector('.root-view') && new Promise(ok => { requestAnimationFrame(() => ok(true)); setTimeout(() => ok(false), 1000); })"), 6000);
      await drawn("at first");
      if (i % 3 === 0) { await send("new_tab"); await until("hidden", async () => !(await state()).tools); await sleep(400); await send("close_tab", { id: (await state()).active }); await until("back", async () => (await state()).tools); await sleep(300); await drawn("after another tab"); }
      await send("shortcut", { name: "dev_tools" }); await until("closed", async () => !(await state()).tools && !(await toolsPage())); await sleep(300);
    }
  });
  await test("closing a tab closes its developer tools too", async () => {
    await send("go", { text: base + "/second", new_tab: true }); await until("page", async () => (await state()).tabs.length === 2 && !(await state()).loading);
    await send("shortcut", { name: "dev_tools" }); await until("open", async () => (await state()).tools && await toolsPage(), 15000);
    await send("close_tab", { id: (await state()).active }); await until("gone", async () => (await state()).tabs.length === 1 && !(await toolsPage()));
  });
  await test("Inspect in a page's menu opens the developer tools beside it", async () => {
    await go(base + "/link", "Link"); const t = await site("/link");
    for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x: 200, y: 300, button: "right", clickCount: 1 });
    await popupOpen("Inspect"); await sleep(400); await pick("Inspect"); await until("open", async () => (await state()).tools, 15000); await send("tools_close"); await until("closed", async () => !(await toolsPage()));
  });
  await test("developer tools can have their own window, and come back", async () => {
    await go(base + "/link", "Link"); await send("shortcut", { name: "dev_tools" }); await until("open", async () => (await state()).tools, 15000);
    await click("#tools-window"); await until("own window", async () => !(await state()).tools && await toolsPage());
    await send("tools_side", { side: "right" }); await until("back", async () => (await state()).tools);
    await send("tools_close"); await until("closed", async () => !(await toolsPage()));
  });
  const manifest = more => JSON.stringify({ manifest_version: 3, name: "From the store", version: "1.0", content_scripts: [{ matches: ["http://127.0.0.1/*"], js: ["c.js"] }], action: { default_popup: "p.html" }, icons: { 48: "i.png" }, ...more });
  const dot = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGM4YSNCEmIY1TCqYfhqAACQMxgQN89sbgAAAABJRU5ErkJggg==", "base64");
  const files = { "manifest.json": manifest(), "c.js": "document.documentElement.dataset.store = 'here'", "p.html": "<title>Its popup</title>popup", "i.png": dot, "_metadata/verified_contents.json": "[]" };
  await test("an extension is added straight from its page in Chrome's store, and keeps its number", async () => {
    const good = makeCrx(files); crxFiles.set(good.id, good.file);
    await go(base, "Home"); await seen("no offer elsewhere", `$("store").hidden`);
    await go(`${base}/detail/from-the-store/${good.id}`, "In the store"); await seen("offered", `!$("store").hidden && $("store-add").textContent === "Add to Dust"`);
    await click("#store-add"); const text = await popupOpen("From the store"); if (!text.includes("http://127.0.0.1/*")) throw new Error(text);
    await sleep(500); await pick("Add extension");
    const e = await until("listed", async () => (await state()).extensions[0], 15000);
    same([e.id, e.store], [good.id, true], "number"); await seen("said so", `$("store-text").textContent === "You have this extension."`);
    await seen("its button, with its picture", `!!document.querySelector('#buttons [data-button="ext:${good.id}"] img')`);
    const runs = async () => { await go(base + "/second", "Second"); await go(base, "Home"); return await run(await site(base + "/"), "document.documentElement.dataset.store ?? null") === "here"; };
    await until("runs", runs); await stop(); await launch(); await go(base, "Home"); await until("still runs after a restart", runs);
    await click(`[data-button="ext:${good.id}"]`); await until("its popup", async () => { const s = await state(); return s.tabs.find(t => t.id === s.active).title === "Its popup"; });
    await send("close_tab", { id: (await state()).active });
    await send("extension_update", { id: good.id }); await until("nothing newer", async () => (await state()).notice.includes("already the newest"));
    same(fs.readdirSync(path.join(dir, "Extensions")).length, 1, "copies");
  });
  await test("the store page's own button adds too, but no other site can ask for that", async () => {
    const press = async part => { const t = await site(part); for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x: 60, y: 50, button: "left", buttons: 1, clickCount: 1 }); };
    const id = (await state()).extensions[0].id, asked = storeRequests.length;
    await go(`${base}/detail/x/${id}`, "In the store"); await send("notice_done"); await press("/detail/"); await until("asked the store", () => storeRequests.length === asked + 1); await until("answered", async () => (await state()).notice.includes("already the newest"));
    await go(base + "/second", "Second"); await run(await site("/second"), 'document.body.innerHTML = "<a href=dust-add: style=position:fixed;left:40px;top:40px;font-size:30px>press</a>"'); await press("/second"); await sleep(600);
    same([storeRequests.length, (await state()).address.includes("/second")], [asked + 1, true], "another site");
  });
  await test("a file from the store that was changed, or is another one, is refused", async () => {
    const before = storeRequests.length, bad = makeCrx(files, { spoil: true }), other = makeCrx(files); crxFiles.set(bad.id, bad.file); crxFiles.set("a".repeat(32), other.file);
    for (const id of [bad.id, "a".repeat(32)]) { await go(`${base}/detail/x/${id}`, "In the store"); await send("notice_done"); await click("#store-add"); await until("refused", async () => (await state()).notice.includes("security check")); }
    await go(`${base}/detail/x/${"b".repeat(32)}`, "In the store"); await click("#store-add"); await until("not there", async () => (await state()).notice.includes("no file"));
    same([storeRequests.length - before, (await state()).extensions.length, fs.readdirSync(path.join(dir, "Extensions")).length], [3, 1, 1], "nothing added");
  });
  await test("the list of extensions opens, switches and pins each of them", async () => {
    await go(base, "Home"); const e = (await state()).extensions[0], on = async () => (await state()).extensions[0].on;
    await click('[data-button="extensions"]'); const text = await popupOpen("Allow extensions"); for (const part of ["From the store", "On some websites", "Discover more extensions", "Manage extensions"]) if (!text.includes(part)) throw new Error(text);
    const press = async selector => run(await popup(), `document.querySelector(${JSON.stringify(selector)}).click()`);
    await press(".extension .flip"); await until("off", async () => !await on()); await popupOpen("Off"); await press(".allow .flip"); await until("all on", on); await popupOpen("On some websites"); await press(".allow .flip"); await until("all off", async () => !await on()); await press(".extension .flip"); await until("on", on);
    await popupOpen("On some websites"); await press(".extension .open"); await until("its popup", async () => { const s = await state(); return s.tabs.find(t => t.id === s.active).title === "Its popup"; }); await popupGone(); await send("close_tab", { id: (await state()).active });
    await click('[data-button="extensions"]'); await popupOpen(e.name); await press(".extensions .head .icon"); await popupGone();
  });
  await test("toolbar buttons are pinned, unpinned and moved by hand", async () => {
    await go(base, "Home"); const e = (await state()).extensions[0], own = "ext:" + e.id;
    const names = async () => run(await ui(), `[...$("buttons").children].map(b => b.dataset.button)`), has = async (name, on) => until(`${name} ${on}`, async () => (await names()).includes(name) === on);
    const right = async name => run(await ui(), `document.querySelector('[data-button="${name}"]').dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 900, clientY: 60 }))`);
    await has("print", false); await right("media"); await popupOpen("Unpin from toolbar"); await pick("Unpin from toolbar"); await popupGone(); await has("media", false);
    await run(await ui(), `$("home").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 100, clientY: 60 }))`);
    await popupOpen("Toolbar buttons"); await pick("Print"); await has("print", true); await popupOpen("Toolbar buttons"); await pick("Music and video"); await has("media", true); await popupOpen("Toolbar buttons"); await popupKey("Escape", 27); await popupGone();
    await click('[data-button="extensions"]'); await popupOpen("From the store"); await run(await popup(), `document.querySelector(".extension .pin").click()`); await has(own, false);
    await popupOpen("From the store"); await run(await popup(), `document.querySelector(".extension .pin").click()`); await has(own, true); await popupKey("Escape", 27); await popupGone();
    const place = async name => run(await ui(), `(r => [r.left + r.width / 2, r.top + r.height / 2])(document.querySelector('[data-button="${name}"]').getBoundingClientRect())`);
    const mouse = async (type, [x, y], buttons) => cdp(await ui(), "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });
    const before = await names(), from = await place(before[2]), to = await place(before[0]), known = (await state()).panel;
    await mouse("mouseMoved", from, 0); await mouse("mousePressed", from, 1); for (const part of [0.3, 0.7, 1.1]) await mouse("mouseMoved", [from[0] + (to[0] - from[0]) * part, from[1]], 1);
    await mouse("mouseReleased", [to[0] + (to[0] - from[0]) * 0.1, from[1]], 0);
    await until("carried to the front", async () => { const now = (await state()).look.buttons; return now[0] === before[2] && now[1] === before[0]; }); same((await state()).panel, known, "a carried button is not pressed");
    await stop(); await launch(); same((await names())[0], before[2], "after a restart");
    send("extension_remove", { id: e.id }); await popupOpen("Remove"); await sleep(500); await pick("Remove"); await has(own, false); same((await state()).look.buttons.includes(own), false, "its button");
  });
  part = 7;
  const row = async () => (await state()).tabs.map(t => t.title[0] + (t.group ? "*" : "")).join("");
  const named = async title => (await state()).tabs.find(t => t.title === title).id;
  const box = async title => run(await ui(), `(r => ({ left: r.left, width: r.width, y: r.top + r.height / 2 }))(tabNodes.get(${await named(title)}).node.getBoundingClientRect())`);
  /** Carries a tab by its middle until its left edge is at this place. */
  const carryTab = async (title, left, check) => {
    await sleep(350); const b = await box(title), view = await ui(), x = b.left + b.width / 2, by = left - b.left;
    const mouse = (type, x, buttons) => cdp(view, "Input.dispatchMouseEvent", { type, x, y: b.y, button: "left", buttons, clickCount: 1 });
    await mouse("mousePressed", x, 1); for (const part of [0.1, 0.4, 0.7, 1]) { await mouse("mouseMoved", x + by * part, 1); await sleep(40); }
    if (check) await check(); await mouse("mouseReleased", x + by, 0); await sleep(250);
  };
  await test("a tab is dragged into a group from either side, and out again", async () => {
    await go(base, "Home");
    for (const [p, t] of [["/second", "Second"], ["/box", "Box"], ["/link", "Link"]]) { await send("go", { text: base + p, new_tab: true }); await until(t, async () => { const s = await state(); return s.tabs.find(x => x.id === s.active).title === t && !s.loading; }); }
    await send("tab_menu", { id: await named("Second"), x: 50, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group"); await popupOpen("Ungroup"); await popupKey("Escape", 27); await popupGone();
    same(await row(), "HS*BL", "at first");
    const slot = async title => (await box(title)).left;
    await carryTab("Box", await slot("Box") - 40, async () => { if (!await run(await ui(), `!!tabNodes.get(${await named("Box")}).node.dataset.color`)) throw new Error("it does not show that it would join"); });
    await until("joined from the right", async () => await row() === "HS*B*L");
    await carryTab("Home", await slot("Home") + 40); await until("joined from the left", async () => await row() === "H*S*B*L");
    await carryTab("Home", await slot("Home") + 3); same(await row(), "H*S*B*L", "a small move changes nothing");
    await carryTab("Box", await slot("Box") + 40); await until("left it to the right", async () => await row() === "H*S*BL");
    await carryTab("Home", await slot("Home") - 40); await until("left it at the edge of the row", async () => await row() === "HS*BL");
    const s = await box("Second"), l = await box("Link"); await carryTab("Link", s.left + s.width - 50 + 2); await until("carried far", async () => await row() === "HS*L*B");
    await carryTab("Box", (await slot("Box")) + 45); same(await row(), "HS*L*B", "an ungrouped tab at the end stays ungrouped");
  });
  await test("a tab dropped on a folded group goes into it, and the group opens", async () => {
    await send("select_tab", { id: await named("Box") }); await send("fold_group", { group: (await state()).groups[0].id }); await until("folded", async () => (await state()).groups[0].folded);
    await sleep(400); await carryTab("Box", (await box("Box")).left - 25); await until("in it", async () => { const s = await state(); return s.tabs.find(t => t.title === "Box").group && !s.groups[0].folded; });
  });
  const pinned = async name => (await state()).look.buttons.includes(name);
  await test("a left click pins from the menu, the profile menu and a side panel", async () => {
    const click = async label => run(await popup(), `document.querySelector('[aria-label$=": ${label}"]').click()`);
    await send("menu", { x: 600, y: 60 }); await popupOpen("New tab"); const was = await pinned("print"); await click("Print"); await until("changed", async () => await pinned("print") !== was);
    await popupOpen("New tab"); await click("Print"); await until("back", async () => await pinned("print") === was); await popupOpen("Toolbar buttons"); await pick("Toolbar buttons"); await popupOpen("Private window"); await popupKey("Escape", 27); await popupGone();
    await send("profile_menu", { x: 600, y: 60 }); await popupOpen("Manage profiles"); await click("Profile"); await until("unpinned", async () => !await pinned("profile")); await popupOpen("Manage profiles"); await click("Profile"); await until("pinned", () => pinned("profile")); await popupKey("Escape", 27); await popupGone();
    await send("panel", { name: "history" }); await until("panel", async () => (await state()).panel); const on = await pinned("history");
    await run(await ui(), '$("panel-pin").click()'); await until("other", async () => await pinned("history") !== on); await run(await ui(), '$("panel-pin").click()'); await until("same", async () => await pinned("history") === on); await send("panel", { name: null });
  });
  await test("a menu closes by itself when the mouse leaves it, and at a press anywhere else", async () => {
    const mouse = (x, y, down = 0) => fs.writeFileSync(path.join(dir, "mouse"), `${x} ${y} ${down}`);
    const list = async () => { mouse(900, 900); await send("toolbar_menu", { name: null, x: 400, y: 60 }); await popupOpen("Toolbar buttons"); await sleep(300); };
    await list(); await sleep(1200); await popupOpen("Toolbar buttons");
    mouse(20, 60); await sleep(200); await pick("Print"); await popupOpen("Toolbar buttons"); await sleep(200); await popupOpen("Toolbar buttons");
    mouse(900, 900); await popupGone(); await list(); mouse(900, 900, 1); await popupGone(); mouse(900, 900); fs.rmSync(path.join(dir, "mouse"));
  });
  await test("a minimized window lets its page rest", async () => {
    await go(base + "/box", "Box"); const seen = async () => run(await site("/box"), "document.visibilityState"); same(await seen(), "visible", "at first");
    const show = how => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "minimize.ps1"), "-ProcessId", child.pid, "-How", how]);
    show(7); await until("hidden", async () => await seen() === "hidden"); show(4); await until("visible again", async () => await seen() === "visible");
  });
}
} catch (e) { failed++; console.log(e.message); } finally {
  await stop();
  for (const f of fs.readdirSync(downloads)) if (f.includes(String(stamp))) fs.rmSync(path.join(downloads, f), { force: true });
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  server.closeAllConnections(); server.close(); silent.close();
}
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
