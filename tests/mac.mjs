// Drives Dust.app on a real Mac through its debugging port, against a server on that Mac. It needs a debug build.
// Usage: node tests/mac.mjs [--app=dist/mac/Dust.app] [--shots=folder]
import { execFileSync, spawn } from "node:child_process";
import { createServer } from "node:http";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const option = (name, usual = "") => process.argv.find(a => a.startsWith(`--${name}=`))?.slice(name.length + 3) ?? usual;
const app = path.resolve(option("app", "dist/mac/Dust.app")), exe = path.join(app, "Contents/MacOS/Dust"), shots = option("shots") && path.resolve(option("shots"));
if (process.platform !== "darwin") { console.error("This needs a Mac."); process.exit(2); }
if (!fs.readFileSync(exe).includes("DUST_TEST_DATA")) { console.error("The tests need a debug build."); process.exit(2); }
if (shots) fs.mkdirSync(shots, { recursive: true });

const OWN = "https://browser-ui.invalid/", sleep = ms => new Promise(r => setTimeout(r, ms));
const bridge = `(() => { try { return typeof chrome === "undefined" ? "none" : typeof chrome.webview === "undefined" ? "none" : "there"; } catch (e) { return String(e); } })()`;
const pages = {
  "/": `<title>Home</title><h1>Home page</h1>`,
  "/second": `<title>Second</title>second`,
  "/frames": `<title>Frames</title><script>said = {}; onmessage = e => { said.inner = e.data; };</script><iframe src="/inner"></iframe><iframe id="own" src="${OWN}" onload="said.own = 'loaded'"></iframe>`,
  "/inner": `<script>parent.postMessage(${bridge}, "*")</script>`,
  "/link": `<title>Link</title><body style="margin:0"><a href="/second" target="_blank" style="display:block;height:100vh">link</a>`,
  "/pops": `<title>Pops</title><script>opened = window.open("/second")</script>`,
  "/form": `<title>Form</title><body style="margin:0"><input id="box" autofocus style="width:300px;height:200px">`,
  "/film": `<title>Film</title><body style="margin:0"><button id="b" style="width:300px;height:200px" onclick="note('click'); document.documentElement.requestFullscreen().then(() => note('granted'), e => note(String(e)))">all</button><script>notes = []; const from = Date.now(), note = what => notes.push(Date.now() - from + ' ' + what); onfullscreenchange = () => note('now ' + !!document.fullscreenElement); onresize = () => note(innerWidth + 'x' + innerHeight);</script>`,
};
const server = createServer((request, response) => {
  const page = pages[request.url];
  response.writeHead(page ? 200 : 404, { "Content-Type": "text/html; charset=utf-8" });
  response.end(page && `<!doctype html>${page}`);
});
const free = () => new Promise(done => { const s = net.createServer(); s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => done(port)); }); });
await new Promise(done => server.listen(0, "127.0.0.1", done));
const base = `http://127.0.0.1:${server.address().port}`, data = fs.mkdtempSync(path.join(os.tmpdir(), "dust-mac-")), port = await free();

let said = "";
const child = spawn(exe, [], { env: { ...process.env, DUST_TEST_DATA: data, DUST_TEST_PORT: String(port) } });
for (const stream of [child.stdout, child.stderr]) stream.on("data", d => { said += d; });
const ended = new Promise(done => child.on("exit", (code, signal) => done(signal ?? code)));
let gone; ended.then(how => { gone = how; });

const targets = async () => { try { return (await (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(3000) })).json()).filter(t => t.type === "page"); } catch { return []; } };
const sockets = new Map();
let last = 0;
async function cdp(target, method, params = {}) {
  let s = sockets.get(target.id);
  if (!s) {
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    s = { ws, waiting: new Map() };
    ws.onmessage = m => { const d = JSON.parse(m.data); s.waiting.get(d.id)?.(d); s.waiting.delete(d.id); };
    ws.onclose = () => { sockets.delete(target.id); s.waiting.forEach(f => f({ error: "closed" })); };
    await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = () => no(new Error("no connection to the page")); });
    sockets.set(target.id, s);
  }
  const id = ++last;
  return new Promise(done => { s.waiting.set(id, done); setTimeout(() => done({ error: "timeout" }), 5000); s.ws.send(JSON.stringify({ id, method, params })); });
}
async function run(target, expression) {
  if (!target) throw new Error("there is no such page");
  const r = await cdp(target, "Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.error || r.result.exceptionDetails) throw new Error(JSON.stringify(r.error ?? r.result.exceptionDetails.exception?.description));
  return r.result.result.value;
}
async function until(what, check, ms = 10000) {
  const end = Date.now() + ms;
  for (let now; ;) {
    try { now = await check(); if (now) return now; } catch (e) { now = e.message; }
    if (gone !== undefined) throw new Error(`Dust ended (${gone}) while waiting for: ${what}`);
    if (Date.now() > end) throw new Error(`timed out waiting for: ${what} (last: ${JSON.stringify(now)})`);
    await sleep(80);
  }
}
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: got ${JSON.stringify(a)}, expected ${JSON.stringify(b)}`); };
const ui = async () => (await targets()).find(t => t.url === OWN), menu = async () => (await targets()).find(t => t.url === `${OWN}menu`), site = async part => (await targets()).find(t => t.url.startsWith(base + part));
const sites = async () => (await targets()).filter(t => !t.url.startsWith(OWN)).length;
const state = async () => run(await ui(), "state");
const front = s => s.tabs.find(t => t.id === s.active);
const click = async (target, x, y) => { for (const type of ["mousePressed", "mouseReleased"]) await cdp(target, "Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 }); };
/** A press where a thing of Dust's own is, as a person would do it. */
const press = async selector => {
  const target = await ui(), at = await run(target, `(r => [r.x + r.width / 2, r.y + r.height / 2])(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
  await click(target, ...at);
};
const go = async (text, title) => {
  const target = await ui();
  await run(target, `(b => { b.focus(); b.select(); })(document.getElementById("address"))`);
  await cdp(target, "Input.insertText", { text });
  for (const type of ["keyDown", "keyUp"]) await cdp(target, "Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, ...(type === "keyDown" ? { text: "\r" } : {}) });
  if (title) await until(`the page "${title}"`, async () => { const s = await state(); return s.view === "web" && !s.loading && front(s).title === title; });
};
/** Chromium drops clicks on a page that isn't drawn yet, which is sooner than a person can click. */
const drawn = async part => { const target = await site(part); await run(target, "new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done, 100))))"); return target; };
const mac = script => execFileSync("osascript", ["-l", "JavaScript", "-e", `ObjC.import("CoreGraphics"); ${script}`], { encoding: "utf8" });
/** Dust's windows that the Mac itself has on the screen. Each website lies in one of its own. */
const seen = () => JSON.parse(mac(`JSON.stringify(ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(17, 0))).filter(w => w.kCGWindowOwnerPID === ${child.pid}).map(w => ({ id: w.kCGWindowNumber, ...w.kCGWindowBounds })))`));
const windows = () => seen().map(w => w.id);
/** A click of the Mac's own mouse. Unlike those of the debugging port it also gives the keyboard to what is clicked. */
const hand = async (part, x, y) => reach(await drawn(part), x, y);
const reach = async (target, x, y) => {
  const [width, height] = await run(target, "[innerWidth, innerHeight]"), all = seen(), its = all.find(w => Math.abs(w.Width - width) < 2 && Math.abs(w.Height - height) < 2);
  if (!its) throw new Error(`no window has the size of the page, ${width}x${height}: ${JSON.stringify(all)}`);
  mac(`for (const kind of [5, 1, 2]) { $.CGEventPost(0, $.CGEventCreateMouseEvent($(), kind, $.CGPointMake(${its.X + x}, ${its.Y + y}), 0)); delay(0.1); }`);
};
/** Presses the keys d, u, s and t of the Mac's own keyboard, for whoever has it. */
const type = () => mac(`for (const key of [2, 32, 1, 17]) for (const down of [true, false]) { $.CGEventPost(0, $.CGEventCreateKeyboardEvent($(), key, down)); delay(0.05); }`);
const picture = name => { if (shots) try { execFileSync("screencapture", ["-x", path.join(shots, `${name}.png`)]); } catch { console.log("      (no picture of the screen)"); } };

let failed = 0;
async function test(name, work) {
  const start = Date.now();
  try { await work(); console.log(`ok    ${name} (${Date.now() - start} ms)`); } catch (e) {
    failed++; console.log(`FAIL  ${name}: ${e.message}`); picture(`failed-${failed}`);
    // The next test starts with one tab, whatever happened here.
    try { for (let s = await state(); s.tabs.length > 1; s = await state()) { await run(await ui(), `send("close_tab", { id: ${s.active} })`); await sleep(300); } } catch { /* it will say so itself */ }
  }
}

await test("the window opens with Dust's own page", async () => {
  await until("Dust's own page", async () => (await state())?.type === "state", 60000);
  await until("the menu's page", async () => run(await menu(), "document.readyState === 'complete'"));
  const s = await state();
  same([s.view, s.tabs.length], ["start", 1], "what it shows");
  same(await run(await ui(), "getComputedStyle(document.getElementById('captions')).display"), "none", "the buttons of a Windows window");
  picture("start");
});
await test("an address opens a page below the toolbar", async () => {
  await go(`${base}/`, "Home");
  same((await state()).security, "local", "the connection");
  await until("the keyboard in the page", async () => run(await site("/"), "document.hasFocus()"), 3000);
  const [inside, own] = [await run(await site("/"), "[innerWidth, innerHeight]"), await run(await ui(), "[innerWidth, innerHeight, Math.round(document.getElementById('chrome').getBoundingClientRect().bottom)]")];
  const expected = [own[0] - 16, own[1] - own[2] - 8];
  if (inside.some((n, i) => Math.abs(n - expected[i]) > 2)) throw new Error(`the page is ${inside}, expected about ${expected}`);
  await sleep(500);
  picture("page");
});
await test("back, forward and reload", async () => {
  await go(`${base}/second`, "Second");
  await press("#back"); await until("Home", async () => front(await state()).title === "Home");
  await press("#forward"); await until("Second", async () => front(await state()).title === "Second");
  await run(await site("/second"), "window.old = true");
  await press("#reload"); await until("a new page", async () => run(await site("/second"), "document.readyState === 'complete' && !window.old"));
});
await test("tabs open, change and close", async () => {
  await press("#new-tab"); await until("two tabs", async () => { const s = await state(); return s.tabs.length === 2 && s.view === "start"; });
  await go(`${base}/`, "Home");
  const [one, two] = (await state()).tabs;
  same(await sites(), 2, "pages of the engine");
  await run(await ui(), `send("select_tab", { id: ${one.id} })`); await until("the first tab", async () => (await state()).active === one.id);
  same([await run(await site("/second"), "document.hidden"), await run((await targets()).find(t => t.url === `${base}/`), "document.hidden")], [false, true], "which page is hidden");
  await run(await ui(), `send("close_tab", { id: ${two.id} })`); await until("one tab", async () => (await state()).tabs.length === 1);
  await until("one page of the engine", async () => await sites() === 1);
});
await test("websites can't talk to the program", async () => {
  await go(`${base}/frames`, "Frames");
  same(await run(await site("/frames"), bridge), "none", "the page");
  await until("the frame inside", async () => await run(await site("/frames"), "said.inner") === "none");
  same(await run(await site("/frames"), `fetch(${JSON.stringify(OWN)}).then(() => "came", () => "refused")`), "refused", "Dust's own files");
  await run(await site("/frames"), `void (location.href = ${JSON.stringify(OWN)})`);
  await sleep(700);
  same([await run(await site("/frames"), bridge), (await targets()).filter(t => t.url === OWN).length], ["none", 1], "after a try to go to Dust's own page");
});
await test("a click opens a tab, and a page alone none", async () => {
  await go(`${base}/pops`, "Pops");
  same([await run(await site("/pops"), "opened"), (await state()).tabs.length], [null, 1], "without a click");
  await go(`${base}/link`, "Link");
  await click(await drawn("/link"), 200, 200);
  await until("a second tab", async () => { const s = await state(); return s.tabs.length === 2 && front(s).title === "Second"; });
  await run(await ui(), `send("close_tab", { id: state.active })`); await until("one tab", async () => (await state()).tabs.length === 1);
});
await test("nothing is allowed without asking", async () => {
  await go(`${base}/`, "Home");
  same(await run(await site("/"), "new Promise(done => navigator.geolocation.getCurrentPosition(() => done('given'), e => done(e.code)))"), 1, "the place of this Mac");
});
await test("the menu opens, and its line works", async () => {
  const before = windows();
  await press("#menu");
  const lines = await until("the lines", async () => { const n = await run(await menu(), "document.querySelectorAll('#root button').length"); return n === 4 && n; });
  const [its] = await until("the menu's window", () => { const more = windows().filter(w => !before.includes(w)); return more.length === 1 && more; });
  await sleep(300); picture("menu"); same(lines, 4, "lines");
  await run(await menu(), "[...document.querySelectorAll('#root button')].find(b => b.textContent.includes('New tab')).click()");
  await until("a new tab", async () => (await state()).tabs.length === 2);
  await until("the menu gone", () => !windows().includes(its));
  await sleep(500); same(windows().includes(its), false, "the menu, a while later");
  await run(await ui(), `send("close_tab", { id: state.active })`); await until("one tab", async () => (await state()).tabs.length === 1);
});
await test("people can type into a website, and into the address bar again", async () => {
  await go(`${base}/form`, "Form");
  const box = async () => run(await site("/form"), "document.getElementById('box').value"), address = async () => run(await ui(), "document.getElementById('address').value"), keyboard = async () => [await run(await site("/form"), "document.hasFocus()"), await run(await ui(), "document.hasFocus()")];
  await hand("/form", 100, 100);
  await sleep(500); type(); await sleep(500);
  same([await box(), await keyboard()], ["dust", [true, false]], "what a click and the keys did, and who has the keyboard: the website, Dust");
  const [x, y] = await run(await ui(), "(r => [r.x + r.width / 2, r.y + r.height / 2])(document.getElementById('address').getBoundingClientRect())");
  await reach(await ui(), x, y);
  await sleep(500); type(); await sleep(500);
  same([await box(), (await address()).endsWith("dust"), await keyboard()], ["dust", true, [false, true]], "after a click on the address bar");
  // Opened from the address bar, a website with a box to write in gets the keys without a click.
  await go(`${base}/second`, "Second"); await go(`${base}/form`, "Form"); await drawn("/form");
  await sleep(500); type(); await sleep(500);
  same([await box(), await keyboard()], ["dust", [true, false]], "without a click");
  picture("typing");
});
await test("a page can take the whole screen and gives it back", async () => {
  await go(`${base}/film`, "Film");
  await hand("/film", 100, 100);
  try { await until("the whole screen", async () => (await state()).fullscreen); } catch (e) { throw new Error(`${e.message}; the page: ${JSON.stringify(await run(await site("/film"), "notes"))}`); }
  await sleep(1500);
  same((await state()).fullscreen, true, "the whole screen, a while later");
  same(await run(await site("/film"), "Math.abs(innerWidth - screen.width) < 3 && innerHeight > screen.height - 60"), true, "that the page fills the screen"); picture("whole-screen");
  await run(await site("/film"), "document.exitFullscreen()");
  await until("the toolbar again", async () => !(await state()).fullscreen);
  await sleep(1500);
});
await test("a crashed page says so, and loads again", async () => {
  await go(`${base}/`, "Home");
  cdp(await site("/"), "Page.crash");
  await until("the message", async () => (await state()).view === "crashed");
  await run(await ui(), `send("reload")`);
  await until("Home again", async () => { const s = await state(); return s.view === "web" && !s.loading && front(s).title === "Home"; });
});
await test("closing the last tab ends Dust in order", async () => {
  await run(await ui(), `send("close_tab", { id: state.active })`).catch(() => {}); // its answer may not come any more
  const how = await Promise.race([ended, sleep(15000).then(() => "nothing")]);
  same(how, 0, "how it ended");
});

if (gone === undefined) child.kill("SIGKILL");
server.close(); server.closeAllConnections();
const log = path.join(data, "Engine", "chromium.log");
if (failed) console.log(`\nWhat Dust said:\n${said.slice(-6000)}\n${fs.existsSync(log) ? fs.readFileSync(log, "utf8").slice(-6000) : ""}`);
await sleep(300);
fs.rmSync(data, { recursive: true, force: true, maxRetries: 5 });
console.log(failed ? `\n${failed} failed.` : "\nAll of it works.");
process.exit(failed ? 1 : 0);
