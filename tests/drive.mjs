// Drives the real browser through its debugging port, against a server on this computer.
// Usage: node tests/drive.mjs [--keys]
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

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
  "/icon": `<title>Icon</title><link rel="icon" href="/dot.png"><input id="box" value="hello world"><p>text</p>`,
  "/popup": `<title>Popup</title><script>window.open("/second")</script>`,
};
const server = createServer((req, res) => {
  if (!req.headers.host.startsWith("127.")) plainRequests.push(req.headers.host + req.url);
  if (req.url.startsWith("/file/")) {
    res.writeHead(200, { "Content-Type": "application/octet-stream", "Content-Disposition": `attachment; filename="${req.url.slice(6)}"` });
    return res.end("harmless text");
  }
  if (req.url === "/dot.png") { res.writeHead(200, { "Content-Type": "image/png" }); return res.end(Buffer.from("iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGM4YSNCEmIY1TCqYfhqAACQMxgQN89sbgAAAABJRU5ErkJggg==", "base64")); }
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

let debugPort, child;
async function launch() {
  debugPort = 9400 + Math.floor(Math.random() * 500);
  child = spawn(exe, ["--data-dir", dir], { env: { ...process.env, ...(withKeys ? {} : { BROWSER_TEST_BACKGROUND: "1" }), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
    `--remote-debugging-port=${debugPort} --host-resolver-rules="MAP silent.test:443 127.0.0.1:${silentPort},MAP *.test 127.0.0.1:${port}"` } });
  const mine = child;
  mine.stderr.on("data", d => console.log(`      browser: ${d}`));
  mine.on("exit", code => { if (!mine.stopping) console.log(`      BROWSER EXITED with code ${code}`); });
  await until("window ready", async () => (await uis()).length === 1 && await run(await ui(), "!!state && state.type === \"state\""), 15000);
}
const targets = async () => { try { return (await (await fetch(`http://127.0.0.1:${debugPort}/json`)).json()).filter(t => t.type === "page"); } catch { return []; } };
const uis = async () => (await targets()).filter(t => t.url.startsWith("https://browser-ui.invalid"));
const sockets = new Map();
let nextId = 1;
async function cdp(target, method, params = {}) {
  let s = sockets.get(target.id);
  if (!s) {
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    s = { ws, waiting: new Map() };
    ws.onmessage = m => { const d = JSON.parse(m.data); s.waiting.get(d.id)?.(d); s.waiting.delete(d.id); };
    ws.onclose = () => { sockets.delete(target.id); s.waiting.forEach(f => f({ error: "closed" })); };
    await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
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

const keys = text => {
  const out = execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "keys.ps1"), "-ProcessId", child.pid, "-Keys", text], { encoding: "utf8" });
  if (!out.includes("sent")) throw new Error("the browser window was not in front, so no keys were sent");
};

let failed = 0;
async function test(name, body) {
  const at = Date.now();
  try { await body(); console.log(`ok    ${name} (${Date.now() - at} ms)`); }
  catch (e) { failed++; console.log(`FAIL  ${name}\n      ${e.message}`); }
}
const stop = async () => { child.stopping = true; try { execFileSync("taskkill", ["/PID", child.pid, "/T", "/F"], { stdio: "ignore" }); } catch {} sockets.clear(); await sleep(700); };
const downloads = path.join(os.homedir(), "Downloads");

await launch();
try {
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
  if (withKeys) await test("keyboard: new tab, close tab, find and private window", async () => {
    await go(base, "Home");
    const count = (await state()).tabs.length;
    keys("^t");
    await until("new tab", async () => (await state()).tabs.length === count + 1);
    keys("^w");
    await until("closed tab", async () => (await state()).tabs.length === count);
    await until("home", async () => (await state()).address === base + "/");
    keys("^f needle {ENTER}");
    await until("matches", async () => (await state()).find?.count === 3);
    await until("second match", async () => (await state()).find.index === 2);
    keys("{ESC}");
    await until("find closed", async () => !(await state()).find);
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
    same(await run(target, "box.selectionEnd - box.selectionStart"), 5, "Ctrl+A selects");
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
  await test("copy, cut, paste, undo, redo and select all work in pages", async () => {
    await go(base + "/icon", "Icon");
    await editing(await site(base + "/icon"), "#box");
  });
  await test("tabs show the site's icon", async () => {
    await until("icon", async () => run(await ui(), `document.querySelector('.tab[aria-selected=true] img')?.src.startsWith("data:image/png;base64,")`));
  });
  await test("the homepage shows the time, favorites and frequent sites", async () => {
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
} finally {
  await stop();
  for (const f of fs.readdirSync(downloads)) if (f.includes(String(stamp))) fs.rmSync(path.join(downloads, f), { force: true });
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  server.closeAllConnections(); server.close(); silent.close();
}
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
