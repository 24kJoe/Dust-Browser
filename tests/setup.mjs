// Drives the installer and the uninstaller in a folder of their own. The real Dust, its shortcuts and its data are not touched.
// Usage: node tests/setup.mjs, after building both programs. SETUP_EXE and DUST_EXE choose other copies.
import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const setup = path.resolve(process.env.SETUP_EXE ?? "target/debug/dust-setup.exe"), dust = path.resolve(process.env.DUST_EXE ?? "target/debug/dust.exe");
// Only a debug build hides its windows and keeps away from the real Dust. A released one would show itself to whoever sits here.
for (const file of [setup, dust]) if (!fs.readFileSync(file).includes("BROWSER_TEST_BACKGROUND")) { console.error(`${file} is a released build. The tests need a debug build.`); process.exit(2); }

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "dust-setup-test-")), full = path.join(dir, "DustSetup.exe"), trial = path.join(dir, "trial");
const app = path.join(trial, "Programs", "Dust"), exe = path.join(app, "dust.exe"), data = path.join(trial, "Dust");
const sleep = ms => new Promise(r => setTimeout(r, ms));
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: got ${JSON.stringify(a)}, expected ${JSON.stringify(b)}`); };
async function until(what, check, ms = 15000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) { try { last = await check(); if (last) return last; } catch (e) { last = e.message; } await sleep(80); }
  throw new Error(`timed out waiting for: ${what} (last: ${JSON.stringify(last)})`);
}
let failed = 0;
// `--only=words` runs the first test, which makes the installer, and those with these words in their names.
const only = process.argv.find(a => a.startsWith("--only="))?.slice(7);
async function test(name, body) {
  if (only && fs.existsSync(full) && !new RegExp(only).test(name)) return;
  const at = Date.now();
  try { await body(); console.log(`ok    ${name} (${Date.now() - at} ms)`); } catch (e) { failed++; console.log(`FAIL  ${name}\n      ${e.message}`); }
}

// As on a computer with nothing else on it: no other program may lend a file by being in the PATH.
for (const name of Object.keys(process.env)) if (name.toLowerCase() === "path") delete process.env[name];
process.env.PATH = `${process.env.SystemRoot}\\System32;${process.env.SystemRoot}`;

// What a run that was cut short left behind would lead this one to folders of its own.
try { execFileSync("reg", ["delete", "HKCU\\Software\\DustTrial", "/f"], { stdio: "ignore" }); } catch {}

const programs = [];
/** Opens the window and lets the test look into it. */
async function open(program, args = [], language = "en") {
  const port = 11200 + Math.floor(Math.random() * 300);
  const child = spawn(program, [...args, "--trial", trial], { env: { ...process.env, BROWSER_TEST_BACKGROUND: "1", BROWSER_TEST_LANGUAGE: language, BROWSER_TEST_ARGUMENTS: `--remote-debugging-port=${port}` } });
  programs.push(child);
  const target = await until("the window", async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(t => t.type === "page"));
  const ws = new WebSocket(target.webSocketDebuggerUrl), waiting = new Map();
  ws.onmessage = m => { const d = JSON.parse(m.data); waiting.get(d.id)?.(d); };
  await new Promise(r => { ws.onopen = r; });
  // A window that closes no longer answers what made it close.
  ws.onclose = () => { for (const answer of waiting.values()) answer({ result: { result: {} } }); };
  let id = 0;
  const cdp = (method, params = {}) => new Promise(r => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const run = async expression => { const r = await cdp("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true }); if (r.result.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description); return r.result.result.value; };
  const shot = async name => { if (!process.env.DUST_SHOTS) return; const r = await cdp("Page.captureScreenshot", { format: "png" }); if (r.result) fs.writeFileSync(path.join(process.env.DUST_SHOTS, `setup-${name}.png`), Buffer.from(r.result.data, "base64")); else console.log(`      no picture: ${JSON.stringify(r.error)}`); };
  await until("its first page", () => run(`!$("welcome").hidden`));
  return { run, shot, child, sees: async name => until(name, () => run(`!$("${name}").hidden`)), press: name => run(`$("${name}").click()`), over: () => until("closed", () => child.exitCode !== null) };
}
const quiet = (program, ...args) => execFileSync(program, [...args, "--quiet", "--trial", trial], { stdio: "pipe" });
const registry = name => { try { return /REG_SZ\s+(.*)/.exec(execFileSync("reg", ["query", "HKCU\\Software\\DustTrial\\Dust", "/v", name], { stdio: "pipe" }).toString())?.[1].trim(); } catch { return null; } };
const files = folder => fs.existsSync(folder) ? fs.readdirSync(folder).sort() : [];
const cut = `[...document.querySelectorAll("button, h1, p, label span")].filter(n => n.offsetWidth && n.scrollWidth > n.clientWidth + 1).map(n => n.textContent)`;

try {
  await test("both programs become one small file", async () => {
    execFileSync(setup, ["--pack", dust, full]);
    const whole = fs.statSync(setup).size + fs.statSync(dust).size;
    if (fs.statSync(full).size >= whole * .8) throw new Error(`${fs.statSync(full).size} of ${whole} bytes`);
  });
  await test("Dust is installed with its shortcuts", async () => {
    const w = await open(full); await sleep(900); await w.shot("welcome");
    same(await w.run(`[$("title").textContent, $("start").textContent, $("desktop").checked, $("for-data").hidden]`), ["Dust", "Install", true, true], "first page");
    await w.press("start"); await w.sees("working"); await sleep(1100); await w.shot("working"); await w.sees("finished"); await sleep(1300); await w.shot("finished");
    same(await w.run(`[$("end-title").textContent, $("open").hidden, $("far").textContent]`), ["Dust is ready", false, "100%"], "last page"); await w.press("end"); await w.over();
    same(files(app), ["dust-ring.ico", "dust.exe", "uninstall.exe"], "files"); same([files(path.join(trial, "menu")), files(path.join(trial, "desktop"))], [["Dust.lnk"], ["Dust.lnk"]], "shortcuts");
    same(fs.readFileSync(exe).equals(fs.readFileSync(dust)), true, "the same program"); same(fs.statSync(path.join(app, "uninstall.exe")).size, fs.statSync(setup).size, "the uninstaller has no Dust in it");
    same([registry("DisplayName"), registry("UninstallString")], ["Dust", `"${path.join(app, "uninstall.exe")}" --remove`], "what Windows knows");
  });
  await test("over an open Dust it asks first, and closes it the usual way", async () => {
    const running = spawn(exe, ["--data-dir", data], { env: { ...process.env, BROWSER_TEST_BACKGROUND: "1" } }); programs.push(running); running.on("error", () => {});
    await until("Dust's own files", () => fs.existsSync(path.join(data, "Engine"))); await sleep(2500);
    const w = await open(full); same(await w.run(`$("title").textContent`), "Dust is already here", "first page"); await w.run(`$("desktop").checked = false`);
    await w.press("start"); await w.sees("running"); same(running.exitCode, null, "still open"); await w.shot("running"); await w.press("close-dust"); await w.sees("finished"); same(running.exitCode, 0, "closed by itself");
    same([files(app), files(path.join(trial, "desktop"))], [["dust-ring.ico", "dust.exe", "uninstall.exe"], []], "afterwards"); await w.press("end"); await w.over();
  });
  await test("a damaged installer changes nothing", async () => {
    const bad = path.join(dir, "Bad.exe"), bytes = fs.readFileSync(full); bytes[bytes.length - 5000] ^= 255; fs.writeFileSync(bad, bytes); const before = fs.statSync(exe).mtimeMs;
    const w = await open(bad); await w.press("start"); await w.sees("finished"); same(await w.run(`[$("end-title").textContent, $("end-about").textContent, $("again").hidden]`), ["That didn't work", "This installer is damaged. Download it again.", false], "what it says");
    same(fs.statSync(exe).mtimeMs, before, "the program"); await w.press("end"); await w.over();
  });
  await test("removing keeps what the person has in it, and other people's files", async () => {
    fs.writeFileSync(path.join(app, "mine.txt"), "mine"); fs.writeFileSync(path.join(trial, "menu", "Dust notes.lnk"), "not a shortcut of ours"); fs.writeFileSync(path.join(data, "kept"), "1");
    const w = await open(setup, ["--remove"]); await sleep(900); await w.shot("remove"); same(await w.run(`[$("title").textContent, $("start").textContent, $("data").checked, $("for-desktop").hidden]`), ["Remove Dust?", "Remove", false, true], "first page");
    await w.press("start"); await w.sees("working"); await sleep(1000); await w.shot("removing"); await w.sees("finished"); await sleep(400); await w.shot("removed"); same(await w.run(`$("end-about").textContent.includes("still here")`), true, "last page"); await w.press("end"); await w.over();
    same([files(app), files(path.join(trial, "menu")), registry("DisplayName"), fs.existsSync(path.join(data, "kept"))], [["mine.txt"], ["Dust notes.lnk"], null, true], "what is left"); fs.rmSync(path.join(app, "mine.txt"));
  });
  await test("the uninstaller removes itself, and the data only when asked to", async () => {
    quiet(full); same(files(app).length, 3, "installed quietly"); quiet(path.join(app, "uninstall.exe"), "--remove", "--data-too");
    await until("all gone", () => !fs.existsSync(app) && !fs.existsSync(data) && registry("DisplayName") === null);
  });
  await test("the place can be chosen, and Dust moves there with its shortcuts", async () => {
    const other = path.join(trial, "Elsewhere"), now = path.join(other, "Dust"); fs.mkdirSync(path.join(other, "Inner"), { recursive: true }); quiet(full); fs.copyFileSync(path.join(trial, "menu", "Dust.lnk"), path.join(trial, "desktop", "Dust - Dev.lnk"));
    const w = await open(full); same(await w.run(`$("place-path").textContent`), app, "where it is"); await w.press("place"); await w.sees("where"); await until("drives", () => w.run(`$("drives").children.length > 0`)); await sleep(500); await w.shot("where");
    const into = async folder => { await w.run(`tell("look", { folder: ${JSON.stringify(folder)} })`); await until(folder, () => w.run(`folder === ${JSON.stringify(folder)}`)); };
    await into(trial); await w.press("use"); await until("refused", () => w.run(`$("where-why").textContent.includes("your data")`));
    await into(process.env.SystemRoot); await w.press("use"); await until("refused too", () => w.run(`$("where-why").textContent.includes("administrators")`));
    await into(other); same(await w.run(`$("folders").textContent`), "Inner", "folders"); await w.press("use"); await w.sees("welcome"); same(await w.run(`$("place-path").textContent`), now, "chosen");
    await w.press("start"); await w.sees("finished"); same(await w.run(`$("end-title").textContent`), "Dust is ready", "end"); await w.press("end"); await w.over();
    same([files(now), fs.existsSync(app), registry("InstallLocation")], [["dust-ring.ico", "dust.exe", "uninstall.exe"], false, now], "moved");
    quiet(path.join(now, "uninstall.exe"), "--remove"); await until("gone", () => !fs.existsSync(now)); same([files(path.join(trial, "desktop")), files(path.join(trial, "menu"))], [[], ["Dust notes.lnk"]], "its shortcuts led there");
    quiet(full, "--to", other); same(files(now).length, 3, "quietly"); quiet(path.join(now, "uninstall.exe"), "--remove"); await until("gone again", () => !fs.existsSync(now));
  });
  await test("a forgotten copy is found, brought up to date, and the others go", async () => {
    const lost = path.join(trial, "drive", "Program Files", "Dust"), second = path.join(trial, "drive", "Dust"), stranger = path.join(trial, "drive", "Apps", "Dust");
    for (const folder of [lost, second, stranger]) { fs.mkdirSync(folder, { recursive: true }); fs.writeFileSync(path.join(folder, "dust.exe"), "old"); }
    for (const folder of [lost, second]) fs.writeFileSync(path.join(folder, "uninstall.exe"), "old");
    fs.writeFileSync(path.join(lost, "mine.txt"), "mine"); fs.mkdirSync(data, { recursive: true }); fs.writeFileSync(path.join(data, "kept"), "1");
    const w = await open(full); same(await w.run(`[$("title").textContent, $("place-path").textContent, $("older").textContent.includes(${JSON.stringify(lost)}), $("older").hidden]`), ["A newer Dust", second, true, false], "what it found"); same(await w.run(`$("older").textContent`), `An older copy was found in ${lost}. It goes, and your data stays.`, "its words"); same(await w.run(cut), [], "cut off"); await sleep(500); await w.shot("older");
    await w.press("start"); await w.sees("finished"); await w.press("end"); await w.over();
    same([files(second), files(lost), files(stranger), registry("InstallLocation"), fs.existsSync(path.join(data, "kept"))], [["dust-ring.ico", "dust.exe", "uninstall.exe"], ["mine.txt"], ["dust.exe"], second, true], "what is there now");
    quiet(path.join(second, "uninstall.exe"), "--remove"); await until("gone", () => !fs.existsSync(second)); fs.rmSync(path.join(trial, "drive"), { recursive: true });
  });
  await test("Windows hears that Dust can open links, and forgets it with Dust", async () => {
    const can = (key, name) => { try { return execFileSync("reg", ["query", `HKCU\\Software\\DustTrial\\Software\\${key}`, ...(name ? ["/v", name] : ["/ve"])], { stdio: "pipe" }).toString(); } catch { return ""; } };
    quiet(full); same([can("RegisteredApplications", "Dust").includes("StartMenuInternet\\Dust\\Capabilities"), can("Clients\\StartMenuInternet\\Dust\\Capabilities\\URLAssociations", "https").includes("DustURL"), can("Classes\\DustURL\\shell\\open\\command").includes(`"${exe}" --open "%1"`)], [true, true, true], "known");
    quiet(path.join(app, "uninstall.exe"), "--remove"); await until("gone", () => !fs.existsSync(app)); same([can("RegisteredApplications", "Dust"), can("Classes\\DustURL"), can("Clients\\StartMenuInternet\\Dust")], ["", "", ""], "forgotten");
  });
  const report = path.join(dir, "report.json"), said = () => { const r = JSON.parse(fs.readFileSync(report, "utf8")); fs.rmSync(report); return [r.ok, r.back, r.version]; }, env = { ...process.env, BROWSER_TEST_BACKGROUND: "1" };
  const renew = (program, ...args) => { try { execFileSync(program, [...args, "--from", app, "--report", report, "--data-dir", data, "--trial", trial], { stdio: "ignore", env, timeout: 180000 }); return true; } catch { return false; } };
  const closeIt = async () => { execFileSync("powershell", ["-NoProfile", "-Command", `Get-Process dust,doskey -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq '${exe}' } | Stop-Process -Force; exit 0`], { stdio: "ignore", env: { ...process.env, PATH: `${process.env.PATH};${process.env.SystemRoot}\\System32\\WindowsPowerShell\\v1.0` } }); await sleep(800); };
  await test("a shortcut that still points to the earlier picture gets the new one, and it goes with Dust", async () => {
    quiet(full); const olds = ["dust-planet.ico", "dust-waves.ico"].map(n => path.join(app, n)); for (const f of olds) fs.writeFileSync(f, "earlier"); quiet(full);
    same(olds.every(f => fs.readFileSync(f).equals(fs.readFileSync(path.join(app, "dust-ring.ico")))), true, "the new picture");
    quiet(path.join(app, "uninstall.exe"), "--remove"); await until("gone", () => !fs.existsSync(app));
  });
  await test("an update keeps the version before, opens again, and can be taken back", async () => {
    quiet(full); fs.appendFileSync(exe, "older"); const older = fs.statSync(exe).size; same(renew(full, "--update", "--reopen", "main"), true, "updated"); await closeIt();
    same([files(app), fs.statSync(exe).size === older, fs.statSync(path.join(app, "dust-before.exe")).size === older, said()[0]], [["dust-before.exe", "dust-before.txt", "dust-ring.ico", "dust.exe", "uninstall.exe"], false, true, true], "in its place");
    same(renew(path.join(app, "uninstall.exe"), "--back"), true, "back"); same([files(app), fs.statSync(exe).size, said().slice(0, 2)], [["dust-ring.ico", "dust.exe", "uninstall.exe"], older, [true, true]], "as before");
  });
  await test("a new version that does not start changes nothing, and one that opens no window is taken back", async () => {
    const size = fs.statSync(exe).size, broken = path.join(dir, "Broken.exe"), silent = path.join(dir, "Silent.exe"), where = path.join(process.env.SystemRoot, "System32", "where.exe");
    execFileSync(setup, ["--pack", where, broken]); same(renew(broken, "--update", "--reopen", "main"), false, "refused"); await closeIt(); same([fs.statSync(exe).size, files(app).length, said()[0]], [size, 3, false], "unchanged");
    execFileSync(setup, ["--pack", path.join(process.env.SystemRoot, "System32", "doskey.exe"), silent]); renew(silent, "--update", "--reopen", "main"); await closeIt(); same([fs.statSync(exe).size, files(app).length, said()[0]], [size, 3, false], "taken back");
  });
  await test("an update for later leaves an open Dust alone", async () => {
    const running = spawn(exe, ["--data-dir", data], { env }); programs.push(running); await until("open", () => fs.existsSync(path.join(data, "Engine"))); await sleep(2000); const at = fs.statSync(exe).mtimeMs;
    same(renew(full, "--update", "--when-closed"), true, "waited"); same([running.exitCode, fs.statSync(exe).mtimeMs, fs.existsSync(report)], [null, at, false], "still open"); running.kill(); await closeIt(); quiet(path.join(app, "uninstall.exe"), "--remove", "--data-too"); await until("gone", () => !fs.existsSync(app));
  });
  await test("nothing is cut off in the other languages", async () => {
    for (const [language, way] of [["ar", "rtl"], ["es", "ltr"]]) for (const args of [[], ["--remove"]]) {
      const w = await open(full, args, language); await sleep(500); await w.shot(`${language}${args.length ? "-remove" : ""}`); same([await w.run("document.documentElement.dir"), await w.run(cut)], [way, []], language);
      same(await w.run(`["Remove Dust?", "Install", "Keep Dust", "Dust is ready", "Gathering the dust…"].filter(t => tr(t) === t)`), [], "not translated"); if (!args.length) { await w.press("place"); await w.sees("where"); await sleep(500); await w.shot(`${language}-where`); same(await w.run(cut), [], `${language}, the place`); } await w.press("close"); await w.over();
    }
  });
} finally {
  for (const p of programs) if (p.exitCode === null) try { execFileSync("taskkill", ["/PID", p.pid, "/T", "/F"], { stdio: "ignore" }); } catch {}
  try { execFileSync("reg", ["delete", "HKCU\\Software\\DustTrial", "/f"], { stdio: "ignore" }); } catch {}
  await sleep(500);
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
}
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
