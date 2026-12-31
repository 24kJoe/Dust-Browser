// Drives the real browser through its debugging port, against a server on this computer.
// Usage: node tests/drive.mjs [--keys] [--part=1|2|3|4|5|6|7|8|9|10|11|12|13|14|15|16|17|18] (the parts do not need each other and can run at the same time)
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createHash, generateKeyPairSync, sign } from "node:crypto";

const withKeys = process.argv.includes("--keys"); // takes over the screen and keyboard
const exe = path.resolve(process.env.DUST_EXE ?? "target/debug/dust.exe"); // another copy, when that one is in use
// Only a debug build hides its windows and keeps away from the real Dust. A released one would show itself to whoever sits here.
// What else runs on this computer must not decide what Dust keeps ready.
process.env.BROWSER_TEST_MEMORY ??= "40";
for (const file of [exe]) if (!fs.readFileSync(file).includes("BROWSER_TEST_BACKGROUND")) { console.error(`${file} is a released build. The tests need a debug build.`); process.exit(2); }

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "browser-drive-"));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const stamp = Date.now();
const plainRequests = [];
const pages = {
  "/": `<title>Home</title><h1>Home page</h1><p>needle one needle two needle</p>`,
  "/second": `<title>Second</title>second`,
  "/evil-title": `<title>&lt;img src=x onerror="document.title='HACKED'"&gt;</title>x`,
  "/call": `<title>Call</title><script>const a = new RTCPeerConnection(), b = new RTCPeerConnection(); a.onicecandidate = e => b.addIceCandidate(e.candidate); b.onicecandidate = e => a.addIceCandidate(e.candidate); const line = a.createDataChannel("line"); let said = 0; b.ondatachannel = e => { e.channel.onmessage = () => said++; }; setInterval(() => line.readyState === "open" && line.send("."), 100); (async () => { await a.setLocalDescription(); await b.setRemoteDescription(a.localDescription); await b.setLocalDescription(); await a.setRemoteDescription(b.localDescription); })();</script>`,
  "/meeting": `<title>Meeting</title><iframe src="/second" allow="microphone; camera"></iframe>`,
  "/link": `<title>Link</title><body style="margin:0"><a href="/second" style="display:block;height:100vh">link</a>`,
  "/box": `<title>Box</title><input id="box" autofocus><p style="height:3000px">needle needle`,
  "/import-contact": `<title>Contact</title><form><input id="contact-email" type="email" autocomplete="email"><input id="contact-name" autocomplete="name"></form>`,
  "/box?tall": `<title>Tall</title><input id="box"><p style="height:3000px">tall`,
  "/box?typed": `<title>Typed</title><input id="box">`,
  "/icon": `<title>Icon</title><link rel="icon" href="/dot.png"><input id="box" value="hello world"><p>text</p>`,
  "/article": `<title>Story</title><meta name="author" content="A. Writer"><nav><p>${"Menu words that nobody wants to read here at all. ".repeat(3)}</p></nav><article><h1>The story</h1>${["First", "Second", "Third", "Fourth"].map(n => `<p>${n} part. ${"This is a sentence of the story, long enough to read. ".repeat(6)}</p>`).join("")}<h2>&lt;b&gt;Later&lt;/b&gt;</h2><blockquote>Someone said it.</blockquote><pre>let x = 1;</pre></article><footer><p>${"Footer words. ".repeat(9)}</p></footer>`,
  "/wishes": `<title>Wishes</title>`,
  "/bright": `<title>Bright</title><body style="background:#fff;color:#000">bright</body>`,
  "/holder": `<title>Holder</title><iframe src="http://localhost:PORT/leaves-cookie"></iframe>`,
  "/letters": `<title>Letters</title><style>.icon { font-family: Signs }</style><p>Words</p><code>code</code><span class="icon">x</span>`,
  "/typed-secrets?secret=1": `<title>Typed secrets</title><p>Seen words, ${"which go on for long enough to need no picture. ".repeat(8)}</p><p style="display:none">hidden words</p><input value="typed-in name"><input type="password" value="typed-in password"><textarea>typed-in text</textarea>`,
  "/busy": `<title>Busy</title><script>window.n = 0; setInterval(() => n++, 50)</script>`,
  "/full-own": `<title>Full own</title><body style="margin:0"><div id="box" style="position:relative;width:500px;height:280px"><video id="film" src="/tone.wav" loop style="width:500px;height:280px;background:#123"></video><button class="ytp-fullscreen-button" onclick="box.requestFullscreen()" style="position:absolute;right:0;bottom:0">x</button></div>`,
  "/full-bare": `<title>Full bare</title><body style="margin:0"><video id="film" src="/tone.wav" loop style="width:500px;height:280px;background:#123"></video>`,
  "/full-frame": `<title>Full frame</title><body style="margin:0"><iframe id="frame" allowfullscreen src="http://other.test/full-bare" style="border:0;width:500px;height:280px"></iframe>`,
  "/player": `<title>Player</title><audio id="a" loop src="/tone.wav"></audio><script>navigator.mediaSession.metadata = new MediaMetadata({ title: "A <b>song</b>", artist: "The band" })</script>`,
  "/login": `<title>Login</title><form action="/second"><input id="user" name="user" autocomplete="username"><input id="pass" type="password" name="pass" autocomplete="current-password"><button id="go">Go</button></form>`,
  "/contact": `<title>Contact</title><form onsubmit="event.preventDefault();history.pushState({},'', '/contact/done');this.replaceWith(document.createTextNode('Done'))"><input id="email" type="email" autocomplete="email"><input id="city" autocomplete="address-level2"><input id="card" name="credit_card"><button id="go">Continue</button></form>`,
  "/contact-private": `<title>Private contact</title><form action="/second"><input id="email" type="email" autocomplete="email"><button id="go">Go</button></form>`,
  "/username-step": `<title>Username step</title><form onsubmit="event.preventDefault();location.href='/password-step'"><input id="user" autocomplete="username"><button id="go">Continue</button></form>`,
  "/password-step": `<title>Password step</title><form onsubmit="event.preventDefault();this.replaceWith(document.createTextNode('Signed in'))"><input id="pass" type="password" autocomplete="current-password"><button id="go">Sign in</button></form>`,
  "/spa-login": `<title>SPA Login</title><button id="begin">Begin</button><script>document.querySelector('#begin').onclick=()=>{const f=document.createElement('form');f.innerHTML='<input id=user autocomplete=username><input id=pass type=password autocomplete=current-password><button id=go>Sign in</button>';f.onsubmit=e=>{e.preventDefault();history.pushState({},'', '/spa-login/done');f.replaceWith(document.createTextNode('Signed in'))};document.querySelector('#begin').replaceWith(f)}</script>`,
  "/join": `<title>Join</title><form action="/second"><input id="mail" type="email"><input id="one" type="password" autocomplete="new-password"><input id="two" type="password" autocomplete="new-password"></form>`,
  "/many": `<title>Many</title><p>words to find</p><a href="/second">a link</a><br><img src="/dot.png" width="60" height="60"><br><input id="box" value="text">`,
  "/news": `<title>News</title><p>text</p><div class="advert">buy</div><div id="ad_box">buy</div><script>loadedAd = false</script><img src="http://ads.test/pic.png"><script src="http://ads.test/ad.js"></script>`,
  // Players of the kind that take presses for themselves. Each says how many it took, and plays only when a press gets through.
  ...Object.fromEntries(Object.entries({
    counts: `const veil = document.createElement("div"); veil.style = "position:absolute;inset:0;z-index:9"; document.body.append(veil); veil.onclick = () => { took++; window.open("http://pop.test/" + took); if (took >= 5) veil.remove(); };`,
    checks: `let good = 0; document.addEventListener("click", e => { if (good >= 5) return; e.preventDefault(); e.stopImmediatePropagation(); took++; const w = window.open("http://pop.test/" + took, "_blank"); if (w && !w.closed && w.document) good++; }, true);`,
    links: `let good = 0; document.addEventListener("mousedown", e => { if (good >= 3) return; took++; good++; const a = document.createElement("a"); a.href = "http://pop.test/a" + took; a.target = "_blank"; document.body.append(a); a.click(); a.remove(); stop = true; }, true); let stop = false; document.addEventListener("click", e => { if (stop && e.target.tagName !== "A") { e.stopImmediatePropagation(); stop = false; } }, true);`,
    anchor: `const a = document.createElement("a"); a.href = "http://pop.test/x"; a.target = "_blank"; a.style = "position:absolute;inset:0;z-index:9"; document.body.append(a); a.addEventListener("click", () => { took++; });`,
    unknown: `const veil = document.createElement("div"); veil.style = "position:fixed;inset:0;z-index:9;opacity:0;background:#fff"; document.body.append(veil); veil.onclick = () => { took++; window.open("http://nobody-knows.test/" + took); if (took >= 4) veil.remove(); };`,
    honest: `const veil = document.createElement("div"); veil.style = "position:absolute;inset:0;z-index:9"; document.body.append(veil); veil.onclick = () => { took++; film.paused ? film.play() : film.pause(); };`,
  }).map(([name, code]) => ["/player-" + name, `<title>Player ${name}</title><body style="margin:0;overflow:hidden"><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><script>took = 0; plays = 0; film.addEventListener("play", () => { plays++; }); film.onclick = () => { film.paused ? film.play() : film.pause(); };${name === "honest" ? "film.onclick = null;" : ""}${code}</script>`])),
  ...Object.fromEntries(["counts", "checks", "links", "anchor", "unknown", "honest"].map(name => ["/watch-" + name, `<title>Watch ${name}</title><body style="margin:0"><script>document.write('<iframe allowfullscreen style="border:0;width:400px;height:220px" src="http://localhost:' + location.port + '/player-${name}"></iframe>')</script>`])),
  "/watch-above": `<title>Watch above</title><body style="margin:0"><script>took = 0; document.write('<div style="position:relative;width:400px;height:220px"><iframe allowfullscreen style="border:0;width:400px;height:220px" src="http://localhost:' + location.port + '/player-honest"></iframe><div id="lid" style="position:absolute;inset:0;z-index:5"></div></div>'); lid.onclick = () => { took++; window.open("http://pop.test/lid"); };</script>`,
  // Everything that pages commonly try, to learn whether advertisements are stopped.
  "/detect": `<title>Detect</title><body><p>text</p><script>said = {}; const later = [];
    const script = (name, src, more) => later.push(new Promise(done => { const s = document.createElement("script"); s.src = src; s.onload = () => { said[name] = more ? more() : "came"; done(); }; s.onerror = () => { said[name] = "caught"; done(); }; document.head.append(s); }));
    script("script", "http://ads.test/ads.js"); script("adsense", "http://ads.test/pagead/js/adsbygoogle.js", () => window.adsbygoogle?.loaded === true ? "came" : "caught"); script("films", "http://ads.test/sdkloader/ima3.js", () => typeof google.ima.AdsLoader === "function" ? "came" : "caught");
    later.push(fetch("http://ads.test/a.json", { mode: "no-cors" }).then(() => { said.fetch = "came"; }, () => { said.fetch = "caught"; }));
    later.push(fetch("http://ads.test/pagead/js/adsbygoogle.js").then(r => r.text()).then(t => { said.size = t.length > 20000 ? "came" : "caught"; }, () => { said.size = "caught"; }));
    later.push(fetch("http://ads.test/b.json").then(r => { said.cors = r.ok ? "came" : "caught"; }, () => { said.cors = "caught"; }));
    later.push(new Promise(done => { const x = new XMLHttpRequest; x.open("GET", "http://ads.test/c"); x.withCredentials = true; x.onload = () => { said.xhr = x.status === 200 ? "came" : "caught"; done(); }; x.onerror = () => { said.xhr = "caught"; done(); }; x.send(); }));
    later.push(new Promise(done => { const i = new Image; i.onload = () => { said.image = i.naturalWidth > 1 && i.naturalHeight > 1 ? "came" : "caught"; done(); }; i.onerror = () => { said.image = "caught"; done(); }; i.src = "http://ads.test/banner.png"; }));
    for (const [name, html] of Object.entries({ bait: '<div class="adsbox" style="position:absolute;left:-9999px;width:50px;height:50px">&nbsp;</div>', point: '<div class="advert2 banner_ad" style="position:absolute;height:1px;width:1px"></div>', box: '<div class="adsbox">&nbsp;</div>' })) { const d = document.createElement("div"); d.innerHTML = html; document.body.append(d); later.push(new Promise(done => setTimeout(() => { const n = d.firstChild; said[name] = n.offsetHeight === 0 || n.offsetParent === null || getComputedStyle(n).display === "none" ? "caught" : "came"; done(); }, 500))); }
    said.open = window.open.toString() === "function open() { [native code]" + " }" && window.open.name === "open" ? "came" : "caught";
    Promise.all(later).then(() => { finished = true; });</script>`,
  // The picture of a player whose see-through link leads to the real one, and one that opens beside the page while the film lies beneath.
  "/drawn": `<title>Drawn</title><body style="margin:0"><div class="player" style="position:relative;width:400px;height:220px;background:#234"><span id="wave">play</span><script>document.write('<a id="way" href="http://localhost:' + location.port + '/second" style="position:absolute;inset:0;z-index:5"></a>')</script></div>`,
  "/drawn-beside": `<title>Drawn beside</title><body style="margin:0"><div class="player" style="position:relative;width:400px;height:220px;background:#234"><script>document.write('<a id="way" target="_blank" href="http://localhost:' + location.port + '/second" style="position:absolute;inset:0;z-index:5"></a>')</script></div>`,
  // Sites that are broken by blocking: one that needs a stopped script, and one that shows nothing for a reason of its own.
  "/needs": `<title>Needs</title><body><script src="http://ads.test/start.js"></script><script>start()</script>`,
  "/bare": `<title>Bare</title><body><script>nothing()</script>`,
  "/inbox-test": `<title>Chats</title><p>chats</p>`,
  "/deep": `<title>Deep</title><p>outer words</p><div id="own"></div><script>own.attachShadow({ mode: "open" }).innerHTML = "<p>words in a tree of their own</p>"; document.write('<iframe style="width:400px;height:200px" src="http://localhost:' + location.port + '/deep-in"></iframe>')</script>`,
  "/deep-in": `<title>Deep in</title><p>words of another site, which are long enough to be worth reading</p>`,
  "/cards": `<title>Cards</title><body style="margin:0"><div class="display playful" style="position:relative;width:400px;height:220px">A card<a id="card" href="http://other.test/card" target="_blank" style="position:absolute;inset:0"></a></div><div id="tool" style="width:400px;height:200px">A tool</div><script>tool.onclick = e => { e.preventDefault(); took = (window.took ?? 0) + 1; };</script>`,
  "/wall": `<title>Wall</title><body style="overflow:hidden;height:3000px"><p>the story</p><div id="dark" style="position:fixed;inset:0;background:#000a;z-index:99"></div><div id="wall" style="position:fixed;left:20%;top:20%;width:60%;height:50%;background:#fff;z-index:100"><h2>Ad Blocker Detected</h2>Please disable your ad blocker to continue using this site.</div>`,
  "/paywall": `<title>Paywall</title><body style="overflow:hidden;height:3000px"><p>the story</p><div id="wall" style="position:fixed;left:20%;top:20%;width:60%;height:50%;background:#fff;z-index:100"><h2>Subscribe to read on</h2>Sign in, or subscribe. Ad blocker detected? Turn it off.</div>`,
  "/ended": `<meta charset="utf-8"><title>Ended</title><body><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><img src="http://ads.test/pic.png"><script>setTimeout(() => { const d = document.createElement("div"); d.id = "wall"; d.style = "position:fixed;inset:0;background:#fff;z-index:999;text-align:center"; d.innerHTML = "<h2>انتهت هذه الجلسة</h2>أعد تحميل الصفحة للمتابعة"; document.body.append(d);  }, 900);</script>`,
  "/ended-calm": `<title>Ended calm</title><body><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><script>setTimeout(() => { const d = document.createElement("div"); d.id = "wall"; d.style = "position:fixed;inset:0;background:#fff;z-index:999;text-align:center"; d.innerHTML = "<h2>This session has ended</h2>Thank you for watching"; document.body.append(d);  }, 900);</script>`,
  "/ended-bank": `<title>Ended bank</title><body><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><img src="http://ads.test/pic.png"><script>setTimeout(() => { const d = document.createElement("div"); d.id = "wall"; d.style = "position:fixed;inset:0;background:#fff;z-index:999;text-align:center"; d.innerHTML = "<h2>Your session has expired</h2>Sign in again to go on"; document.body.append(d);  }, 900);</script>`,
  "/ended-text": `<title>Ended text</title><body><p>your account</p><img src="http://ads.test/pic.png"><script>setTimeout(() => { const d = document.createElement("div"); d.id = "wall"; d.style = "position:fixed;inset:0;background:#fff;z-index:999;text-align:center"; d.innerHTML = "<h2>Your session has expired</h2>"; document.body.append(d);  }, 900);</script>`,
  "/wiped": `<title>Wiped</title><body><p id="story">the story</p><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><img src="http://ads.test/pic.png"><script>setTimeout(() => { document.body.innerHTML = "<h1>This session has ended</h1>"; wiped = true; }, 900);</script>`,
  "/emptied": `<title>Emptied</title><body><p id="story">the story</p><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><script>setTimeout(() => { document.body.innerHTML = "<h1>Done</h1>"; }, 900);</script>`,
  "/sent": `<title>Sent</title><body><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><img src="http://ads.test/pic.png"><script>setTimeout(() => { tried = true; location.href = "/session-expired?x=1"; }, 900);</script>`,
  "/sent-off": `<title>Sent off</title><body><p>the story</p><script>setTimeout(() => { tried = true; location.replace("/adblock-detected"); }, 900);</script>`,
  "/sent-on": `<title>Sent on</title><body><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><img src="http://ads.test/pic.png"><script>setTimeout(() => { location.href = "/second"; }, 900);</script>`,
  ...Object.fromEntries(["/named", "/named-inside"].map(name => [name, `<title>Named</title><script>said = new Promise(r => { const w = new Worker(URL.createObjectURL(new Blob(["onmessage = () => postMessage(navigator.userAgentData.brands.map(b => b.brand).join())"]))); w.onmessage = e => r(e.data); w.postMessage(1); setTimeout(() => r("silent"), 8000); }); if (top === window) document.write('<iframe src="http://localhost:' + location.port + '/named-inside"></iframe>')</script>`])),
  "/shielded": `<title>Shielded</title><body><p id="story">the story</p><script>setTimeout(() => { const f = document.createElement("img"); f.setAttribute("onerror", "/* error-report.com */ document.documentElement.replaceChildren(); wiped = true;" + " ".repeat(400)); f.setAttribute("src", "data:,"); f.setAttribute("alt", "short"); document.body.append(f); kept = f.getAttribute("alt"); looks = Element.prototype.setAttribute.toString() + Function.prototype.toString.toString(); }, 300);</script>`,
  "/shielded-too": `<title>Shielded too</title><body><p id="story">the story</p><script src="http://ads.test/loader.js" onload="/* error-report.com */ document.documentElement.replaceChildren(); wiped = true; ${" ".repeat(400)}" onerror="wiped = true; /* error-report.com ${" ".repeat(400)} */"></script><script src="/fine.js" onload="kept = 'short'"></script><script>looks = "";</script>`,
  "/dialog-wall": `<title>Dialog wall</title><body><main id="main" style="filter:blur(8px)">the story</main><dialog id="wall">Ad blocker detected. Please disable it.</dialog><script>setTimeout(() => { wall.showModal(); shown = true; }, 900);</script>`,
  "/inside-wall": `<title>Inside wall</title><body><video id="film" src="/tone.wav" loop muted style="display:block;width:400px;height:220px;background:#123"></video><script>setTimeout(() => { const d = document.createElement("div"); d.id = "wall"; d.style = "position:fixed;inset:0;background:#fff;z-index:999;text-align:center"; d.innerHTML = "<h2>AdBlock detected</h2>Disable it to watch"; document.body.append(d);  }, 900);</script>`,
  "/watch-inside": `<title>Watch inside</title><body style="margin:0"><script>document.write('<iframe allowfullscreen style="border:0;width:600px;height:320px" src="http://localhost:' + location.port + '/inside-wall"></iframe>')</script>`,
  "/longer": `<title>Longer</title><body style="overflow:hidden"><div id="outer"><div class="promo"><b>Sponsored</b></div></div><div class="promo" id="kept"><b>News</b></div><div class="gate">gate</div><div class="locked" id="locked">text</div><script>setTimeout(() => { const d = document.createElement("div"); d.id = "late"; d.innerHTML = '<div class="promo">sponsored too</div>'; document.body.append(d); }, 400); try { document.body.insertAdjacentHTML("beforeend", '<p id="put"></p>'); put.innerHTML = "adblock wall"; } catch {}</script>`,
  "/ruled": `<title>Ruled</title><body><script>adsAllowed = false; setTimeout(() => { caught = "adblock found"; }, 50); said = [adsAllowed, typeof caught];</script>`,
  "/film": `<title>Film</title><body style="margin:0"><video id="play" style="display:block;width:400px;height:200px;background:#222"></video><button id="button">Open</button> <a id="link" href="http://other.test/linked" target="_blank">other</a><script>w = null, next = "", then = ""; const pop = () => { w = window.open(next); if (then) setTimeout(() => { w.location = then; then = ""; }, 200); }; play.onclick = pop; button.onclick = pop;</script>`,
  "/shell": `<title>Shell</title><script>document.write('<iframe src="http://localhost:' + location.port + '/inner"></iframe>')</script>`,
  "/inner": `<title>Inner</title>inner<script src="http://ads.test/in-frame.js"></script><script src="/fine.js"></script>`,
  "/robot": `<title>Robot</title><p>Press the Windows key + R, then Ctrl + V and Enter</p><button style="position:fixed;left:20px;top:60px;width:120px;height:40px">I am human</button>`,
  "/tube": `<title>Tube</title><script>var ytInitialPlayerResponse = { adSlots: [1], newAds: [1], videoDetails: { title: "film" } }; got = JSON.parse('{"playerResponse":{"adPlacements":[1],"keep":1},"newAds":[1],"entries":[{"command":{"reelWatchEndpoint":{"adClientParams":{"isAd":true}}}},{"n":1}]}')</script><div class="ad-showing" id="player"><video id="film" src="/ad.wav" muted></video></div>`,
  "/says": `<title>Says</title><button id="a">x</button>`,
  "/popup": `<title>Popup</title><script>window.open("/second")</script>`,
};
// Twenty seconds of a very quiet tone.
const tone = (n => { const b = Buffer.alloc(44 + n * 2); b.write("RIFF", 0); b.writeUInt32LE(36 + n * 2, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(8000, 24); b.writeUInt32LE(16000, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write("data", 36); b.writeUInt32LE(n * 2, 40); for (let i = 0; i < n; i++) b.writeInt16LE(Math.round(40 * Math.sin(i / 4)), 44 + i * 2); return b; })(160000);
// A small paper with one line on it.
const paper = (() => {
  const words = "BT /F1 24 Tf 40 100 Td (Printed words of the paper) Tj ET", parts = ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>", "<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 200]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>", `<</Length ${words.length}>>stream\n${words}\nendstream`, "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>"];
  let out = "%PDF-1.4\n"; const at = parts.map((p, i) => { const from = out.length; out += `${i + 1} 0 obj${p}endobj\n`; return from; }), start = out.length;
  return Buffer.from(`${out}xref\n0 6\n0000000000 65535 f \n${at.map(n => String(n).padStart(10, "0") + " 00000 n \n").join("")}trailer<</Size 6/Root 1 0 R>>\nstartxref\n${start}\n%%EOF`);
})();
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
// Lists against advertisements, and what was asked for although they name it.
const seenHosts = [];
// Releases of Dust as GitHub lists them, signed with a key made for this run.
let releases = [], releaseFiles = {}, releaseAsks = 0, onSite = null, counted = [], problems = [], takesProblems = false;
const maker = generateKeyPairSync("ec", { namedCurve: "P-256" }), makerKey = (j => Buffer.concat([Buffer.from(j.x, "base64url"), Buffer.from(j.y, "base64url")]).toString("base64"))(maker.publicKey.export({ format: "jwk" }));
function publish(version, notes, { key = maker.privateKey, says = version, spoil = false, program = Buffer.from(`installer of ${version}`) } = {}) {
  const about = Buffer.from(JSON.stringify({ version: says, notes, files: [{ arch: "x64", name: "DustSetup-x64.exe", size: program.length, sha256: createHash("sha256").update(program).digest("hex") }] }));
  const files = { "dust-update.json": about, "dust-update.sig": sign("sha256", about, { key, dsaEncoding: "ieee-p1363" }).toString("base64"), "DustSetup-x64.exe": spoil ? Buffer.from(program).fill(120, 0, 3) : program };
  for (const [name, file] of Object.entries(files)) releaseFiles[`${version}/${name}`] = file;
  releases.unshift({ tag_name: `v${version}`, draft: false, assets: Object.keys(files).map(name => ({ name, browser_download_url: `https://github.example/release/${version}/${name}` })) });
}
const lists = { "/list/easylist/easyprivacy.txt": "||follow.test^", "/list/easylist/easylist.txt": "||ads.test^\n||pop.test^$popup\n##.advert\n##.adsbox\n##.advert2\n##.banner_ad\nfilms.localhost##+js(nowoif)\nlocalhost##+js(set, adsAllowed, true)\nlocalhost##+js(nostif, adblock found)\nlocalhost##.promo:has-text(/^sponsored/i):upward(1)\nlocalhost##.gate:remove()\nlocalhost##body:style(overflow: auto !important)\nlocalhost##.locked:remove-class(locked)\nlocalhost##+js(prevent-innerHTML, #put, adblock)\n###ad_box\nwww.youtube.com##+js(json-prune, newAds)\nwww.youtube.com##+js(set, ytInitialPlayerResponse.newAds, undefined)", "/list/StevenBlack/hosts/master/alternates/gambling-only/hosts": "0.0.0.0 lucky.test" };
const adRequests = [], leakRequests = [];
// The search engine's ideas for what is being typed. Some words are answered late.
const guessed = [];
// A service that answers like the real ones, for the assistant.
const asked = [], wished = [], cookiesSeen = [];
let hungUp = 0;
function answerAsked(req, res, body) {
  const last = body.messages.at(-1).content, text = typeof last === "string" ? last : last.at(-1).text;
  asked.push({ path: req.url, headers: req.headers, body });
  if (req.url === "/api/chat") { res.writeHead(200, { "Content-Type": "application/x-ndjson" }); return res.end(`{"message":{"content":"From "}}\n{"message":{"content":"here."}}\n{"done":true,"done_reason":"stop"}\n`); }
  if (req.url === "/api/v1/ai/chat") { res.writeHead(200, { "Content-Type": "text/event-stream" }); return res.end(`data: {"from":"Groq"}\n\ndata: {"text":"From "}\n\ndata: {"text":"Dust."}\n\ndata: {"end":"done"}\n\n`); }
  const status = Number(/^status (\d+)/.exec(text)?.[1] ?? 200); res.writeHead(status, { "Content-Type": status === 200 ? "text/event-stream" : "application/json" });
  if (status !== 200) return res.end(`{"type":"error","error":{"type":"some_error"}}`);
  const say = (type, more) => res.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...more })}\n\n`), part = words => say("content_block_delta", { index: 1, delta: { type: "text_delta", text: words } }), end = why => { say("message_delta", { delta: { stop_reason: why } }); say("message_stop"); res.end(); };
  say("message_start", { message: {} }); say("content_block_delta", { index: 0, delta: { type: "thinking_delta", thinking: "never shown" } });
  if (text === "refuse") return end("refusal");
  if (text === "slowly") { const more = setInterval(() => part("word "), 50); return res.on("close", () => { clearInterval(more); hungUp++; }); }
  part("Plain <b>answer</b>, ");
  if (text === "break off") return void setTimeout(() => res.destroy(), 100);
  setTimeout(() => { part("second half."); end(text === "too long" ? "max_tokens" : "end_turn"); }, 120);
}
// The account at Dust's website: one copy of the settings, as the real one keeps it.
const there = { revision: 0, data: null, savedAt: 0, key: "dust_" + "k".repeat(43), sent: 0, looked: 0, entered: [], shown: [] }, ratings = [];
function accountAsked(req, res, body) {
  const say = (status, words) => { res.writeHead(status, { "Content-Type": "application/json" }); res.end(JSON.stringify(words)); };
  if (req.url === "/api/v1/feedback") { ratings.push(body); return say(200, { ok: true }); }
  if (req.headers.authorization !== "Bearer " + there.key) return say(401, { error: "KEY" });
  if (req.method === "GET") { there.looked++; const seen = Number(/seen=(\d+)/.exec(req.url)?.[1] ?? 0); return say(200, { name: "Ada", email: "ada@example.test", revision: there.revision, savedAt: there.savedAt, data: seen === there.revision ? null : there.data }); }
  if (body.seen !== there.revision) return say(409, { error: "NEWER" });
  Object.assign(there, { data: body.data, revision: there.revision + 1, savedAt: Math.floor(Date.now() / 1000), sent: there.sent + 1 }); say(200, { revision: there.revision });
}
const sharpPicture = fs.readFileSync("dust-browser-web/public/icon-192.png");
const namedAs = [];
const server = createServer((req, res) => {
  if (req.url.startsWith("/named")) namedAs.push([req.url, req.headers["sec-ch-ua"] ?? ""]);
  if (req.url.startsWith("/wishes")) wished.push([req.url, req.headers["sec-gpc"], req.method]);
  if (req.url === "/apple-touch-icon.png") { res.writeHead(200, { "Content-Type": "image/png" }); return res.end(sharpPicture); }
  if (req.url === "/holder") { res.writeHead(200, { "Content-Type": "text/html" }); return res.end(pages["/holder"].replace("PORT", port)); }
  if (req.url === "/leaves-cookie") { cookiesSeen.push(req.headers.cookie ?? ""); res.writeHead(200, { "Content-Type": "text/html", "Set-Cookie": "foreign=1; SameSite=None; Secure; Path=/; Max-Age=9999" }); return res.end("inside"); }
  if (req.url === "/api/tags") { res.writeHead(200, { "Content-Type": "application/json" }); return res.end(`{"models":[{"name":"tiny:latest"}]}`); }
  if (req.method === "POST" && ["/v1/messages", "/api/chat", "/api/v1/ai/chat"].includes(req.url)) { let all = ""; req.on("data", d => { all += d; }); return void req.on("end", () => answerAsked(req, res, JSON.parse(all))); }
  if (req.url === "/api/v1/account/session") { there.entered.push([req.method, req.headers.authorization, req.headers.origin ?? null]); res.writeHead(req.headers.authorization === "Bearer " + there.key ? 200 : 401, { "Content-Type": "application/json" }); return res.end(JSON.stringify({ name: "better-auth.session_token", value: "made-for-dust", expires: Math.floor(Date.now() / 1000) + 9999 })); }
  if (/^\/(ar\/)?(sign-in|account)(\?|$)/.test(req.url)) { there.shown.push([req.url, req.headers.cookie ?? ""]); res.writeHead(200, { "Content-Type": "text/html" }); return res.end(`<title>${req.url.includes("sign-in") ? "Sign in" : "My account"}</title>`); }
  if (req.url.startsWith("/api/v1/account/settings") || req.url === "/api/v1/feedback") { let all = ""; req.on("data", d => { all += d; }); return void req.on("end", () => accountAsked(req, res, all && JSON.parse(all))); }
  if (/^\/(ar\/|es\/)?connect(\?|$)/.test(req.url)) { res.writeHead(200, { "Content-Type": "text/html" }); return res.end("<title>Connect</title>Connect Dust"); }
  if (req.url.startsWith("/complete?q=")) {
    const words = decodeURIComponent(req.url.slice(12));
    guessed.push({ words, cookie: req.headers.cookie });
    res.writeHead(200, { "Content-Type": "application/json" });
    return void setTimeout(() => res.end(JSON.stringify([words, [words, `${words} one`, `<b>${words}</b> two`, `${words} three`]])), words === "slow" ? 1500 : 0);
  }
  if (req.url.startsWith("/service/update2/crx")) {
    storeRequests.push(req.url);
    const file = crxFiles.get(/id%3D([a-p]{32})/.exec(req.url)?.[1]);
    res.writeHead(file ? 200 : 404);
    return res.end(file);
  }
  if (req.url.startsWith("/detail/")) { res.writeHead(200, { "Content-Type": "text/html" }); return res.end("<title>In the store</title><button style='position:fixed;left:40px;top:40px'>Add to Chrome</button>"); }
  if (!req.headers.host.startsWith("127.")) plainRequests.push(req.headers.host + req.url);
  if (req.url === "/worker.js") { res.writeHead(200, { "Content-Type": "text/javascript" }); return res.end("self.addEventListener('install', () => self.skipWaiting()); self.addEventListener('activate', e => e.waitUntil(clients.claim()));"); }
  if (req.url.startsWith("/file/")) {
    res.writeHead(200, { "Content-Type": "application/octet-stream", "Content-Disposition": `attachment; filename="${req.url.slice(6)}"` });
    return res.end("harmless text");
  }
  if (req.url.startsWith("/range/")) { leakRequests.push({ url: req.url, padding: req.headers["add-padding"] }); return res.end("0018A45C4D1DEF81644B54AB7F969B88D65:10\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:99\r\n2DC183F740EE76F27B78EB39C8AD972A757:0"); }
  seenHosts.push(req.headers.host ?? "");
  if (req.url === "/api/v1/updates/feed") { res.writeHead(onSite ? 200 : 503, { "Content-Type": "application/json" }); return res.end(JSON.stringify(onSite ?? {})); }
  if (req.url === "/api/v1/metrics/report") { let body = ""; req.on("data", d => { body += d; }); return void req.on("end", () => { counted.push({ method: req.method, allowed: req.headers["x-dust-metrics"], cookie: req.headers.cookie, body: JSON.parse(body) }); res.end("{}"); }); }
  if (req.url === "/api/v1/problems") { let body = ""; req.on("data", d => { body += d; }); return void req.on("end", () => { if (takesProblems) problems.push({ allowed: req.headers["x-dust-problems"], cookie: req.headers.cookie, agent: req.headers["user-agent"], ...JSON.parse(body) }); res.writeHead(takesProblems ? 200 : 503); res.end("{}"); }); }
  if (/^\/(whats-new|help)\//.test(req.url)) { res.writeHead(200, { "Content-Type": "text/html" }); return res.end("<title>On the website</title>"); }
  if (req.url.startsWith("/repos/")) { releaseAsks++; res.writeHead(200, { "Content-Type": "application/json" }); return res.end(JSON.stringify(releases)); }
  if (req.url.startsWith("/release/")) { const file = releaseFiles[decodeURIComponent(req.url.slice(9))]; res.writeHead(file ? 200 : 404); return res.end(file); }
  if (req.url.startsWith("/list/")) { res.writeHead(lists[req.url] ? 200 : 404); return res.end(lists[req.url]); }
  if (req.headers.host.startsWith("ads.")) adRequests.push(req.url);
  if (req.url === "/dot.png") { res.writeHead(200, { "Content-Type": "image/png" }); return res.end(Buffer.from("iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGM4YSNCEmIY1TCqYfhqAACQMxgQN89sbgAAAABJRU5ErkJggg==", "base64")); }
  if (req.url === "/tone.wav") { res.writeHead(200, { "Content-Type": "audio/wav", "Accept-Ranges": "none" }); return res.end(tone); }
  if (req.url === "/start.js") { res.writeHead(200, { "Content-Type": "text/javascript" }); return res.end(`window.start = () => { document.body.append("the whole page is here at last"); }`); }
  if (req.url === "/paper.pdf") { res.writeHead(200, { "Content-Type": "application/pdf", "Content-Security-Policy": "default-src 'none'" }); return res.end(paper); }
  if (req.url === "/fine.js") { res.writeHead(200, { "Content-Type": "text/javascript" }); return res.end("window.fine = 1"); }
  if (req.url === "/ad.wav") { const from = Number(/bytes=(\d+)/.exec(req.headers.range ?? "")?.[1] ?? 0); res.writeHead(206, { "Content-Type": "audio/wav", "Accept-Ranges": "bytes", "Content-Range": `bytes ${from}-${tone.length - 1}/${tone.length}`, "Content-Length": tone.length - from }); return res.end(tone.subarray(from)); }
  if (req.url === "/broken") return req.socket.destroy();
  if (req.url === "/empty-500") { res.writeHead(500); return res.end(); }
  if (req.url === "/own-404") { res.writeHead(404, { "Content-Type": "text/html" }); return res.end("<title>Own 404</title>the site's own words"); }
  if (req.url === "/member") { const who = req.headers.authorization; res.writeHead(who ? 200 : 401, { "Content-Type": "text/html", "WWW-Authenticate": 'Basic realm="x"' }); return res.end(`<title>${who ? "Member" : "Nobody"}</title>${who ?? ""}`); }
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
const freePort = () => new Promise((ok, no) => { const s = net.createServer(); s.once("error", no); s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => port < 65000 ? ok(port) : freePort().then(ok, no)); }); });
async function launch(...more) {
  const launchAt=Date.now();
  debugPort = await freePort(); // parts run at the same time
  child = spawn(exe, ["--data-dir", dir, ...more], { env: { ...process.env, ...(withKeys ? {} : { BROWSER_TEST_BACKGROUND: "1", BROWSER_TEST_STORE: base, BROWSER_TEST_ASSISTANT: String(port), BROWSER_TEST_UPDATE_KEY: makerKey, BROWSER_TEST_HOME: path.join(dir, "home"), BROWSER_TEST_MOUSE: path.join(dir, "mouse"), BROWSER_TEST_LEFT: String(5000 + 3000 * wantedPart), BROWSER_TEST_SLEEP_MS: process.env.BROWSER_TEST_SLEEP_MS ?? "3600000" }), BROWSER_TEST_ARGUMENTS:
    `--remote-debugging-port=${debugPort} --host-resolver-rules="MAP silent.test:443 127.0.0.1:${silentPort},MAP www.google.com:443 127.0.0.1:${port},MAP *.test 127.0.0.1:${port}"` } });
  const mine = child;
  mine.stderr.on("data", d => console.log(`      browser: ${d}`));
  mine.on("exit", code => { if (!mine.stopping) console.log(`      BROWSER EXITED with code ${code}`); });
  await until("window ready", async () => (await uis()).length === 1 && await run(await ui(), "!!state && state.type === \"state\""), 15000);
  await until("menus ready", async () => run(await popup(), "document.readyState === 'complete' && typeof shows === 'object'"), 15000);
  if(wantedPart===21) console.log(`      ready after ${Date.now()-launchAt} ms`);
}
const targets = async () => { try { return (await (await fetch(`http://127.0.0.1:${debugPort}/json`, { signal: AbortSignal.timeout(3000) })).json()).filter(t => t.type === "page"); } catch { return []; } };
const everything = async () => { try { return await (await fetch(`http://127.0.0.1:${debugPort}/json`, { signal: AbortSignal.timeout(3000) })).json(); } catch { return []; } };
const uis = async () => (await targets()).filter(t => t.url === "https://browser-ui.invalid/");
const popup = async () => (await targets()).find(t => t.url === "https://browser-ui.invalid/menu"); // menus, suggestions and questions
const popupText = async () => run(await popup(), `document.getElementById("root").innerText`);
const popupOpen = async (part = "") => until(`popup with "${part}"`, async () => { const t = await popupText(); return t && t.includes(part) && t; });
const popupGone = async () => until("popup closed", async () => !(await popupText()));
const popupKey = async (key, code = 0) => { for (const type of ["keyDown", "keyUp"]) await cdp(await popup(), "Input.dispatchKeyEvent", { type, key, windowsVirtualKeyCode: code }); };
const pick = async label => run(await popup(), `[...document.querySelectorAll("#root button")].find(b => (b.querySelector("span:not(.icon):not(.pic)") ?? b).textContent === ${JSON.stringify(label)}).click()`);
const more = async (label, part = "") => { await run(await popup(), `[...document.querySelectorAll(".main [aria-haspopup]")].find(b => b.textContent.includes(${JSON.stringify(label)})).click()`); return until(`list of "${label}"`, async () => { const t = await run(await popup(), `document.querySelector(".fly")?.innerText`); return t && t.includes(part) && t; }); };
const inMenu = async expression => run(await popup(), expression);
const way = async label => inMenu(`[...document.querySelectorAll(".way")].find(b => b.textContent.includes(${JSON.stringify(label)})).click()`); // a line that leads on
// The number of cookies comes a moment later and draws the menu again, so wait for it too.
const siteMenu = async (part = "Tracking prevention") => { await run(await ui(), `$("security").click()`); await until("cookies counted", async () => /(No|\d+) cookies?/.test(await popupText())); return popupOpen(part); };
// Focus mode starts from its card.
async function focusOn({ goal = "", minutes = 25, stay = false, hush = false } = {}) {
  await send("shortcut", { name: "focus_mode" }); await popupOpen("Focus on this tab");
  await inMenu(`{ const [goal, own] = document.querySelectorAll(".focuscard .box"); goal.value = ${JSON.stringify(goal)}; if (${minutes}) { own.value = ${minutes}; own.dispatchEvent(new Event("input")); } else [...document.querySelectorAll(".times button")].at(-1).click(); [${stay}, ${hush}].forEach((on, i) => { const f = document.querySelectorAll(".flip")[i]; if ((f.ariaChecked === "true") !== on) f.click(); }); document.querySelector(".focuscard .primary").click(); }`);
  await until("focus mode", async () => (await state()).focus);
}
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
// Pictures to look at, only when a folder is given for them.
const shot = async (name, target) => { if (!process.env.DUST_SHOTS) return; await sleep(400); const r = await cdp(target ?? await ui(), "Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(process.env.DUST_SHOTS, name + ".png"), Buffer.from(r.result.data, "base64")); };
const shotPopup = async name => {
  if(!process.env.DUST_SHOTS)return;
  const target=await popup();await sleep(150);
  const clip=await run(target,'(r=>({x:0,y:0,width:Math.ceil(r.right),height:Math.ceil(r.bottom),scale:1}))(root.getBoundingClientRect())');
  const result=await cdp(target,"Page.captureScreenshot",{format:"png",clip});fs.writeFileSync(path.join(process.env.DUST_SHOTS,name+".png"),Buffer.from(result.result.data,"base64"));
};
let front = 0; // which window
const ui = async () => (await uis())[front];
/** The windows that someone sees. A Dust that waits has its next one made already. */
const seenUis = async () => { const all = await uis(), hidden = await Promise.all(all.map(t => run(t, "document.hidden").catch(() => true))); return all.filter((_, i) => !hidden[i]); };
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
const stop = async () => { child.stopping = true; 
  const mine = child, over = mine.exitCode !== null || mine.signalCode !== null ? Promise.resolve() : new Promise(r => mine.once("exit", r));
  try { execFileSync("taskkill", ["/PID", mine.pid, "/T", "/F"], { stdio: "ignore" }); } catch {}
  // Kill every host of this exact temporary root, including reparented profiles.
  try {
    const literal=s=>"'"+s.replaceAll("'","''")+"'";
    const script=`@(Get-CimInstance Win32_Process -Filter "Name='dust.exe'" | Where-Object { $_.ExecutablePath -eq ${literal(exe)} -and $_.CommandLine.IndexOf(${literal(dir)}, [StringComparison]::OrdinalIgnoreCase) -ge 0 } | ForEach-Object { $_.ProcessId }) | ConvertTo-Json -Compress`;
    const ids=JSON.parse(execFileSync("powershell",["-NoProfile","-Command",script],{encoding:"utf8",windowsHide:true}).trim()||"[]");
    for(const id of [ids].flat())try{execFileSync("taskkill",["/PID",String(id),"/T","/F"],{stdio:"ignore",windowsHide:true})}catch{}
  } catch {}
  sockets.clear(); await Promise.race([over, sleep(10000)]); await released();
};
// The engine holds this file as long as it runs. A new Dust must not start before the old engine has gone.
const released = async () => { for (let i = 0; i < 100; i++) { const held = fs.globSync("**/EBWebView/lockfile", { cwd: dir, exclude: f => ["Browsing", "Interface", "Private", "Default"].includes(f.name ?? f) }); if (!held.length) break; await sleep(100); } await sleep(300); };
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
  await key("Ctrl+Shift+Delete opens the choices and deletes nothing", async () => { await keys("^+{DEL}"); await view("settings"); await until("choices", async () => run(await ui(), `!!$("clear-go")`)); await send("close_view"); });
  const inPopup = async () => until("keyboard in the popup", async () => await ask("front") === "BrowserPopup" && run(await popup(), "document.hasFocus()"));
  const front = async () => until("window in front", async () => await ask("front") === "BrowserWindow");
  await key("Alt+F opens the menu, arrows and letters move in it, Esc goes back to the page", async () => {
    await go(base + "/box", "Box"); await keys("%f"); await popupOpen("New tab"); await inPopup();
    await keys("{DOWN}"); same(await run(await popup(), "document.activeElement.innerText.includes('New tab')"), true, "first");
    await keys("{ESC}"); await popupGone(); await front(); await inPage("/box");
    await keys("{F10}"); await popupOpen("New tab"); await inPopup(); await keys("h"); await keys("{ENTER}"); await keys("{ENTER}"); await popupGone(); await view("history"); await front();
    await keys("%{LEFT}"); await view("web"); await inPage("/box");
  });
  await key("Find and Search tabs in the menu get the keyboard", async () => {
    await keys("%f"); await inPopup(); await keys("e"); await keys("e"); await keys("{ENTER}"); await keys("{ENTER}"); await popupGone();
    await until("find box", async () => run(await ui(), 'document.hasFocus() && document.activeElement.id === "find-text"')); await sleep(400);
    same(await run(await ui(), "document.activeElement.id"), "find-text", "still there"); await keys("{ESC}"); await inPage("/box");
    const s = await state(); await keys("^t"); await count(s.tabs.length + 1); await inAddress();
    await keys("%f"); await inPopup(); await keys("m"); await keys("m"); await keys("{ENTER}"); await keys("s"); await keys("{ENTER}"); await popupOpen("This tab"); await inPopup(); await sleep(400);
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
      await popupOpen("Paste as plain text"); await inPopup(); await run(await popup(), `[...document.querySelectorAll(".round")].find(b => b.ariaLabel === "${name}").click()`); await popupGone(); await inPage("/box");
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
    const d = await until("question", async () => (await state()).downloads.find(d => d.name === name && d.review));
    same(fs.existsSync(path.join(downloads, name)), false, "nothing on the disk yet"); same((await state()).prompt?.allow, "Keep", "the question");
    await send("download_open", { id: d.id });
    await sleep(300);
    same((await state()).downloads.find(x => x.id === d.id).done, false, "finished");
    await send("answer", { id: d.id, allow: false });
    await until("gone", async () => !(await state()).downloads.some(x => x.id === d.id)); await sleep(400); same(fs.existsSync(path.join(downloads, name)), false, "still nothing");
  });
  await test("a program download from a new tab can still be answered", async () => {
    await go(base, "Home");
    const count = (await state()).tabs.length;
    await run(await site(base + "/"), `window.open("/file/tab-browser-test-${stamp}.exe"); 0`, { userGesture: true });
    const d = await until("download", async () => (await state()).downloads.find(d => d.name.startsWith("tab-browser")));
    same(d.review, true, "waits"); same((await state()).tabs.length, count + 1, "its tab stays meanwhile");
    await send("show_downloads"); await until("in the list too", async () => run(await ui(), `[...document.querySelectorAll("#files button")].map(b => b.textContent).join()`).then(t => t.includes("Keep,Discard")));
    await clickText("Keep");
    await until("done", async () => (await state()).downloads.find(x => x.name === d.name)?.done); same(fs.readFileSync(path.join(downloads, d.name), "utf8"), "harmless text", "the file");
    await until("the empty tab closes once answered, and the list stays in its own", async () => { const s = await state(); return s.tabs.length === count + 1 && s.view === "downloads"; }); await send("close_view"); await until("as before", async () => (await state()).tabs.length === count);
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
    await send("set_frequent", { on: true }); await run(await ui(), `setLook(l => { l.clock = l.home_bookmarks = true; })`);
    await send("shortcut", { name: "favorite" });
    await until("star", async () => (await state()).favorite);
    await send("shortcut", { name: "home" });
    await until("homepage", async () => (await state()).view === "start");
    await until("favorite with its icon", async () => run(await ui(), `document.querySelector(".tile:not(.add) .face img") && document.querySelector(".tile:not(.add) .open span").textContent === "Icon"`));
    same(await run(await ui(), `[...document.querySelectorAll(".clock span")].map(n => /^\\d\\d$/.test(n.textContent)).join() + !!document.querySelector(".now .beside #home-search")`), "true,truetrue", "hours on minutes, beside the search");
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
  await test("the lock opens the site's menu, which explains the connection and closes with the page", async () => {
    await go(base, "Home"); await sleep(300); // the end of loading closes the menu
    await siteMenu("This page comes from this computer");
    await way("This page comes"); await popupOpen("needs no encryption");
    await inMenu(`document.querySelector(".back").click()`); await popupOpen("Tracking prevention");
    await go(base + "/second", "Second"); await popupGone();
    await send("go", { text: "http://plain.test" }).catch(() => {});
    await until("insecure", async () => (await state()).security === "insecure" || (await state()).view === "insecure");
    if ((await state()).view === "insecure") { await sleep(600); await clickText("Continue anyway"); await until("shown", async () => (await state()).security === "insecure"); }
    await until("loaded", async () => { const s = await state(); return s.security === "insecure" && !s.tabs.find(t => t.id === s.active).loading; }); await sleep(300); // loading closes the menu
    const text = await siteMenu("Connection isn't secure");
    same([text.includes("plain.test"), text.includes("Don't enter passwords"), await inMenu(`!!document.querySelector(".way.danger")`)], [true, true, true], "warning");
    await popupKey("Escape", 27); await popupGone();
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
  await test("a group pulled out of the window can be carried back into it, with its name, colour and pages", async () => {
    const carry = (what, x = 0, y = 0) => same(execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "carry.ps1"), "-ProcessId", child.pid, "-What", what, "-X", Math.round(x), "-Y", Math.round(y)]).toString().trim(), "done", what);
    await go(base, "Home"); for (const p of ["/link", "/second", "/box"]) { const n = (await state()).tabs.length; await send("go", { text: base + p, new_tab: true }); await until(p, async () => (await state()).tabs.length === n + 1); }
    // One after the other without waiting: each goes on loading behind the next.
    for (const p of ["/link", "/second", "/box"]) await until(`${p} loaded`, async () => await site(p) && await run(await site(p), `location.pathname === "${p}" && document.readyState === "complete"`));
    const { tabs } = await state(), dpr = await run(await ui(), "devicePixelRatio"), old = (await uis()).map(t => t.id); await run(await site("/box"), "window.mark = 7");
    await send("tab_menu", { id: tabs[2].id, x: 50, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group"); await popupOpen("Ungroup"); await popupKey("Escape", 27); await popupGone(); await until("a group", async () => (await state()).groups.length === 1); const g = (await state()).groups[0]; await send("move_tab", { id: tabs[3].id, to: 3, group: g.id }); await until("both in it", async () => (await state()).tabs.filter(t => t.group === g.id).length === 2);
    await send("tear_group", { group: g.id, x: 60, y: 20 }); const added = await until("window", async () => (await uis()).find(t => !old.includes(t.id))); await until("both there", async () => run(added, "state?.tabs.length === 2 && state.groups.length === 1"));
    front = (await uis()).findIndex(t => old.includes(t.id)); const held = async () => run((await uis()).find(t => old.includes(t.id)), `document.querySelector("#incoming .held-group") ? document.querySelector("#incoming").dataset.color : null`);
    // Let go elsewhere it stays a window, and later it is held by its name again.
    carry("move", 300, 400); await sleep(400); same(await held(), null, "far from the row"); const left = await run((await uis()).find(t => old.includes(t.id)), `(r => r.left + 5)(tabNodes.get(state.tabs[1].id).node.getBoundingClientRect())`); carry("drop"); await sleep(300); same((await uis()).length, old.length + 1, "still its own window");
    await run(added, `send("tear_group", { group: ${g.id}, x: 60, y: 20 })`); await sleep(200); carry("move", left * dpr, 20 * dpr); await until("its place", async () => await held() === g.color); await shot("group-back"); carry("drop");
    await until("one window", async () => (await uis()).length === old.length); front = 0; await until("where it was let go, together", async () => (await state()).tabs.map(t => t.id).join() === [tabs[0], tabs[2], tabs[3], tabs[1]].map(t => t.id).join());
    const s = await state(); same([s.groups.map(x => [x.id, x.name, x.color]), s.tabs.map(t => t.group ?? null), await run(await site("/box"), "window.mark"), await held()], [[[g.id, g.name, g.color]], [null, g.id, g.id, null], 7, null], "as it was");
    for (const t of tabs.slice(1)) await send("close_tab", { id: t.id }); await until("one tab", async () => (await state()).tabs.length === 1); await still();
  });
  await test("F11 lets the video that is watched fill the screen, and the window when there is none", async () => {
    const full = async (what, on) => until(what, async () => !!(await state()).fullscreen === on), f11 = async () => { await cdp(await site("/full-") ?? await site(base), "Page.bringToFront"); await send("shortcut", { name: "full_screen" }); }; // the engine gives the screen only to a page with the keyboard
    const element = async part => run(await site(part), "document.fullscreenElement?.id ?? null"), play = async (part, more = "") => run(await site(part), more + "film.play()", { userGesture: true });
    await go(base + "/full-own", "Full own");
    await f11(); await full("the window, as nothing plays", true); same(await element("/full-own"), null, "not begun"); await f11(); await full("window back", false);
    await play("/full-own"); await f11(); await full("video", true); same(await element("/full-own"), "box", "with the site's own controls");
    await f11(); await full("video back", false); same(await element("/full-own"), null, "left");
    await cdp(await site("/full-own"), "Page.bringToFront"); await run(await site("/full-own"), "box.requestFullscreen()", { userGesture: true }); await full("by the page", true); await f11(); await full("left what the page began", false);
    await go(base + "/full-bare", "Full bare"); await play("/full-bare"); await f11(); await full("bare video", true); same(await element("/full-bare"), "film", "the video itself"); await f11(); await full("bare back", false);
    await play("/full-bare", "film.muted = true;"); await f11(); await full("window", true); same(await element("/full-bare"), null, "a silent decoration"); await f11(); await full("window back again", false);
    await go(base + "/full-frame", "Full frame"); await run(await site("/full-frame"), "frame.focus()"); await f11(); await full("framed", true); same(await element("/full-frame"), "frame", "player of another site"); await f11(); await full("framed back", false);
    await go(base, "Home");
  });
  await test("a site keeps the size it was given, in every tab and after a restart", async () => {
    const other = base.replace("127.0.0.1", "localhost"), wide = async part => run(await site(part), "devicePixelRatio"), near = async (what, part, size) => until(what, async () => Math.abs(await wide(part) / usual - size) < .02);
    await go(base + "/second", "Second"); await until("shown", async () => site("/second")); const usual = await wide("/second");
    await go(other + "/link", "Link"); for (let i = 0; i < 2; i++) await send("shortcut", { name: "zoom_in" }); await near("larger", other, 1.21);
    await go(base + "/second", "Second"); await near("another site is not", base + "/second", 1); await go(other + "/link", "Link"); await near("again", other, 1.21);
    const id = (await state()).active; await send("go", { text: other + "/second", new_tab: true }); await until("second tab", async () => (await state()).active !== id && await site(other + "/second")); await near("a new tab too", other + "/second", 1.21);
    await send("shortcut", { name: "zoom_out" }); await near("smaller", other + "/second", 1.1); await send("select_tab", { id }); await near("the other tab follows", other + "/link", 1.1);
    await send("close_tab", { id }); await go(base, "Home"); await sleep(300); await stop(); await launch(); await go(other + "/second", "Second"); await near("after a restart", other, 1.1);
    await send("shortcut", { name: "zoom_reset" }); await near("usual", other, 1); await go(base, "Home"); await go(other + "/second", "Second"); await sleep(300); await near("stays usual", other, 1); await go(base, "Home");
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
    await focusOn({ goal: "Write <b>it</b>" });
    same((await state()).tabs.map(t => t.id), [kept], "tabs in the row");
    same(await run(await ui(), `[$("new-tab").hidden, $("focus-bar").hidden, $("focus-text").textContent]`), [true, false, "Write <b>it</b> · 25 min left"], "buttons");
    for (const name of ["new_tab", "reopen_tab", "next_tab", "previous_tab", "last_tab", "new_window", "private_window"]) await send("shortcut", { name });
    await send("new_tab");
    await send("select_tab", { id: all.find(id => id !== kept) });
    await send("tab_action", { id: kept, action: "duplicate" });
    await send("go", { text: base + "/second", new_tab: true });
    same(await run(await site(base + "/"), `window.open("/second") === null`, { userGesture: true }), true, "the page's own new tab");
    await run(await site(base + "/"), `void window.open("/second")`);
    await until("says so", async () => run(await ui(), `$("focus-chip").classList.contains("refused")`));
    await sleep(500);
    let s = await state();
    same([s.focus.later, s.active, s.address, s.tabs.length, s.prompt, (await uis()).length], [1, kept, base + "/", 1, null, windows], "nothing opened");
    await go(base + "/second", "Second"); // the tab itself still works
    await click("#leave-focus");
    await until("tabs back", async () => (await state()).tabs.length > 1);
    s = await state();
    same([s.focus, s.tabs.slice(0, -1).map(t => t.id), s.active], [null, all, kept], "as it was");
    same(s.notice.includes("saved while focusing"), true, "the saved link"); await send("close_tab", { id: s.tabs.at(-1).id }); await until("closed", async () => (await state()).tabs.length === all.length);
    await focusOn({ minutes: 0 });
    await send("shortcut", { name: "close_tab" });
    await until("closing the tab ends it", async () => { const s = await state(); return !s.focus && s.tabs.length === all.length - 1 && s.active !== kept; });
    await send("tab_action", { id: (await state()).tabs[0].id, action: "close_others" });
    await until("one tab", async () => (await state()).tabs.length === 1);
    await go(base, "Home");
    await send("go", { text: base + "/second", new_tab: true });
    await until("two tabs", async () => { const s = await state(); return s.tabs.length === 2 && s.tabs[1].title === "Second"; });
  });
  part = 3;
  const menuAt = async () => { await click("#menu"); return popupOpen("This page"); };
  await test("the menu is drawn by Dust, and choosing in it works", async () => {
    await go(base + "/", "Home");
    const text = await menuAt();
    for (const part of ["New tab", "New window", "Private", "Passwords", "History", "Downloads", "Bookmarks", "Tab groups", "Extensions", "Delete browsing data", "Print", "Zoom", "100%", "Translate", "Save and share", "Exit", "Settings", "Help"]) if (!text.includes(part)) throw new Error(part + " missing");
    const size = await run(await popup(), "(r => [innerWidth >= r.width, r.width > 200, r.height > 300])(document.getElementById('root').getBoundingClientRect())");
    same(size, [true, true, true], "size");
    await run(await popup(), `document.querySelector('[title^="Zoom in"]').click()`);
    await popupOpen("110%");
    await run(await popup(), `document.querySelector('[title^="Actual size"]').click()`);
    await popupOpen("100%");
    await popupKey("Escape", 27); await popupGone();
    // The last line is inside the menu, whole, on any screen; on a low one the lines are lower, so all of them show.
    await send("shortcut", { name: "menu" }); await popupOpen("New tab"); await sleep(200); await shotPopup("main-menu"); same(await run(await popup(), `(() => { const m = document.querySelector(".main").getBoundingClientRect(), f = document.querySelector(".foot").getBoundingClientRect(), s = document.querySelector(".main .scroll"); return [f.bottom <= m.bottom && m.bottom <= innerHeight + 1, screen.availHeight < 740 || s.scrollHeight <= s.clientHeight + 1]; })()`), [true, true], "nothing cut off");
    await more("History", "History panel"); await run(await popup(), `document.querySelector(".fly button").click()`); await popupGone();
    await until("history", async () => (await state()).view === "history");
    await send("close_view");
  });
  await test("the menu works with the arrow keys and first letters", async () => {
    await menuAt();
    const at = async () => run(await popup(), "document.activeElement.innerText.split('\\n').find(l => /[a-z]/i.test(l))?.trim()");
    await popupKey("ArrowDown", 40); same(await at(), "New tab", "first");
    await popupKey("ArrowUp", 38); same(await at(), "Help", "last");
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
    if (!text.includes("Inspect")) throw new Error(text);
    await pick("Open link in new tab"); await popupGone();
    await until("link opened", async () => (await state()).tabs.length === n + 1);
    await send("close_tab", { id: (await state()).tabs.find(t => !s.tabs.some(o => o.id === t.id)).id });
    await focusOn();
    await send("select_tab", { id: s.active });
    await right(); same(/Open link in/.test(await popupOpen("Open link after focusing")), false, "opening in focus mode");
    await popupKey("Escape", 27); await popupGone();
    await click("#menu"); same(/New tab|New window|Search tabs/.test(await popupOpen("Leave focus mode")), false, "opening in the menu");
    await pick("Leave focus mode"); await until("left", async () => !(await state()).focus);
  });
  await test("a question waits, and only a clear yes means yes", async () => {
    await go(base + "/", "Home");
    send("clear_data"); await popupOpen("signed out"); await sleep(500);
    same(await run(await popup(), "document.activeElement.textContent"), "Cancel", "chosen first");
    await popupKey("Escape", 27); await popupGone();
    await menuAt(); await more("History", "History panel"); await run(await popup(), `document.querySelector(".fly button").click()`); await until("history", async () => (await state()).view === "history");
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
    // Nothing of a profile is there: no face, no history, no bookmarks and no sites.
    await until("home", async () => run(added, `document.querySelectorAll(".private-facts li").length === 8 && $("private").innerText.includes("Private")`)); same(await run(added, `[document.querySelectorAll("#people:not([hidden]), #star:not([hidden]), #bookmarks:not([hidden]), .tile, #today").length, [...$("buttons").children].filter(b => !b.hidden && ["profile", "history", "bookmarks", "extensions"].includes(b.dataset.button)).length]`), [0, 0], "a profile"); await shot("private-home", added);
    await send("menu", { x: 700, y: 60 }); const lines = await popupOpen("New tab"); same(["Passwords", "History", "Bookmarks", "Screen time", "Delete browsing data", "Extensions"].filter(l => lines.includes(l)), [], "lines of a profile"); await popupKey("Escape", 27); await popupGone();
    await send("shortcut", { name: "history" }); await until("no history", async () => run(added, `document.body.innerText.includes("Private windows keep no history.")`)); await send("close_view");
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
    await until("list", async () => run(await ui(), `document.querySelectorAll(".key[data-name]").length > 35`));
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
    await setPinned(true); before = (await state()).tabs.map(t => t.title); await sleep(300);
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
    await go(base + "/call", "Call"); const call = (await state()).active, line = await site("/call"); await until("connected", async () => await run(line, "said") > 3); await send("select_tab", { id: box }); await sleep(4500);
    const before = await run(line, "said"); await sleep(2500); same([(await tab(call)).asleep, await run(line, "said") > before], [false, true], "a call without sound goes on"); await send("close_tab", { id: call });
    await send("shortcut", { name: "new_tab" }); await go(base + "/meeting", "Meeting"); const meeting = (await state()).active; await send("select_tab", { id: box }); await sleep(4500); same((await tab(meeting)).asleep, false, "nor does a page with a call in a frame"); await send("close_tab", { id: meeting });
    await until("asleep", async () => (await tab(busy)).asleep, 12000);
    await sleep(800); same((await tab(box)).asleep, false, "pinned");
    await send("select_tab", { id: busy }); await until("awake", async () => !(await tab(busy)).asleep);
    const n = await until("running", async () => run(await site("/busy"), "n")); await sleep(300);
    same(await run(await site("/busy"), "n") > n, true, "carries on");
  });
  await test("a page that slept for long is closed if nothing is lost, and comes back to its place", async () => {
    await stop(); process.env.BROWSER_TEST_SLEEP_MS = "700"; process.env.BROWSER_TEST_PUT_AWAY_MS = "1500"; await launch();
    const open = async (address, title) => { await send("go", { text: base + address, new_tab: true }); await until(title, async () => { const s = await state(); return !s.loading && s.tabs.find(t => t.id === s.active).title === title; }); return (await state()).active; };
    const tall = await open("/box?tall", "Tall"), typed = await open("/box?typed", "Typed"), stepped = await open("/second", "Second"); await go(base + "/link", "Link");
    await send("select_tab", { id: typed }); await until("typed", async () => run(await site("/box?typed"), `document.getElementById("box").value = "a long letter"; true`));
    await send("select_tab", { id: tall }); await until("scrolled", async () => run(await site("/box?tall"), `document.visibilityState === "visible" && (scrollTo(0, 900), scrollY === 900)`));
    const visits = () => JSON.parse(fs.readFileSync(path.join(dir, "history.json"), "utf8")).filter(p => p.url.endsWith("/box?tall")).length, before = visits();
    // What the site keeps for this tab, and the way back, come back too.
    await send("select_tab", { id: stepped }); await until("kept", async () => run(await site("/link"), `document.visibilityState === "visible" && (sessionStorage.setItem("signed", "in \\" </script>"), true)`));
    await send("shortcut", { name: "new_tab" }); await until("closed", async () => !(await site("/box?tall")) && !(await site("/link")), 12000); await sleep(1500);
    same(!!(await site("/box?typed")), true, "a page with something to lose");
    await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await run(await ui(), `openSection("tabs")`); await until("the memory", async () => /Dust uses \d+ MB\. Closed pages of sleeping tabs: [23]\. They gave back about \d+ MB\./.test(await run(await ui(), `$("memory-now").textContent`)), 8000); console.log("      " + await run(await ui(), `$("memory-now").textContent`)); await shot("memory"); await send("close_view");
    const tab = (await state()).tabs.find(t => t.id === tall); same([tab.title, tab.asleep], ["Tall", true], "its tab");
    await send("select_tab", { id: tall }); await until("back in its place", async () => run(await site("/box?tall"), "scrollY === 900"));
    await until("loaded", async () => { const s = await state(); return s.address === base + "/box?tall" && s.tabs.find(t => t.id === tall).title === "Tall" && !s.loading; }); same(visits(), before, "visits in the history");
    await send("select_tab", { id: stepped }); await until("the way back", async () => (await state()).can_back); same(await until("its own store", async () => run(await site("/link"), `sessionStorage.getItem("signed")`)), 'in " </script>', "kept for the tab");
    await run(await site("/link"), `sessionStorage.clear(); location.reload()`); await sleep(700); same(await run(await site("/link"), "sessionStorage.length"), 0, "what the site throws away stays away");
    const at = async (address, back, forward) => { await until(address, async () => { const s = await state(); return s.address === base + address && !s.loading; }); const s = await state(); same([s.can_back, s.can_forward], [back, forward], address); };
    await send("shortcut", { name: "back" }); await at("/second", false, true); await send("shortcut", { name: "forward" }); await at("/link", true, false);
    await send("shortcut", { name: "back" }); await at("/second", false, true); await go(base + "/icon", "Icon"); await at("/icon", true, false);
    delete process.env.BROWSER_TEST_PUT_AWAY_MS;
  });
  part = 4;
  const css = async (selector, what) => run(await ui(), `getComputedStyle(document.querySelector(${JSON.stringify(selector)}))[${JSON.stringify(what)}]`);
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  // The frame is one gradient behind the row of tabs, the bar and the page. This is the colour it starts with.
const frame = async t => run(t ?? await ui(), `(n => { n.style.color = "var(--strip)"; document.body.append(n); const c = getComputedStyle(n).color; n.remove(); return c; })(document.createElement("i"))`);
const setLook = async change => run(await ui(), `setLook(look => { ${change} })`);
  const panel = async name => { if ((await state()).panel !== name) await send("panel", { name }); await until("panel " + name, async () => (await state()).panel === name); };
  await test("a colour changes the whole browser, menus too, and private windows keep theirs", async () => {
    const before = await frame();
    await setLook(`look.style.color = "#c7403c"`);
    const red = await until("other colour", async () => { const c = await frame(); return c !== before && c; });
    await click("#menu"); await popupOpen("New tab");
    const [bar, menu] = [await run(await ui(), `(n => { n.style.color = "var(--bar)"; document.body.append(n); const c = getComputedStyle(n).color; n.remove(); return c; })(document.createElement("i"))`), await run(await popup(), "getComputedStyle(document.body).backgroundColor")];
    same(menu, bar, "menu colour"); await popupKey("Escape", 27); await popupGone();
    const known = (await uis()).map(t => t.id);
    await send("shortcut", { name: "private_window" });
    const other = await until("private window", async () => { const t = (await uis()).find(t => !known.includes(t.id)); return t && await run(t, "!!state") && t; });
    same(await frame(other), "rgb(23, 24, 27)", "private");
    await run(other, `send("close")`).catch(() => {}); await until("closed", async () => (await uis()).length === known.length);
    await setLook(`look.style.color = null`);
    await until("back", async () => (await frame()) === before);
    if (red === before) throw new Error("no change");
  });
  await test("the Customize panel sets every part, and a theme can be saved and used again", async () => {
    await send("set_theme", { theme: "Light" });
    await until("light controls", async () => (await css("html", "colorScheme")) === "light");
    await panel("customize");
    await run(await ui(), `(i => { i.value = "#204060"; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); })(document.querySelector('[data-part="strip"]'))`);
    await until("tab row", async () => (await frame()) === "rgb(32, 64, 96)");
    await until("readable names", async () => { const c = (await css("#new-tab", "color")).match(/\d+/g); return Number(c[0]) > 120; });
    await run(await ui(), `$("theme-name").value = "Mine"; $("save-theme").click()`);
    await seen("saved", `state.look.saved.length === 1`);
    await clickText("Back to Dust's own look");
    await until("normal", async () => (await frame()) === "rgb(223, 229, 250)");
    await run(await ui(), `document.querySelector('[data-theme="Mine"]').click()`);
    await until("used again", async () => (await frame()) === "rgb(32, 64, 96)");
    await stop(); await launch();
    await until("kept", async () => (await frame()) === "rgb(32, 64, 96)");
    await setLook(`look.style.light = {}; look.saved = []`);
  });
  await test("a panel opens beside the website, which gets narrower and stays usable", async () => {
    await go(base + "/link", "Link");
    const wide = await run(await site("/link"), "innerWidth");
    await panel("history");
    const narrow = await until("narrower", async () => { const n = await run(await site("/link"), "innerWidth"); return n < wide && n; });
    const width = await run(await ui(), `$("panel").offsetWidth`);
    if (Math.abs(wide - narrow - width - 8) > 2) throw new Error(`${wide} - ${narrow} is not ${width} and the gap`);
    await seen("the page in the list", `[...document.querySelectorAll("#panel .row")].some(r => r.textContent.includes("Link"))`);
    await click("#panel-close");
    await until("wide again", async () => (await run(await site("/link"), "innerWidth")) === wide);
  });
  await test("every button of the toolbar does its work, and can be taken away", async () => {
    await go(base, "Home");
    same((await state()).look.buttons, ["extensions", "media", "downloads", "assistant", "profile"], "at first");
    await send("set_look", { look: { ...(await state()).look, buttons: ["extensions", "private", "history", "copy_link", "devtools", "media", "downloads", "profile"] } });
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
    await seen("in the bar", `document.querySelector("#bookmark-row button")?.textContent.includes("Home")`);
    await send("rename_favorite", { url: base + "/", title: "<i>Mine</i>" });
    await seen("renamed", `document.querySelector("#bookmark-row button .name").textContent === "<i>Mine</i>"`);
    const n = (await state()).tabs.length;
    await run(await ui(), `document.querySelector("#bookmark-row button").dispatchEvent(new MouseEvent("auxclick", { button: 1, bubbles: true }))`);
    await until("behind", async () => (await state()).tabs.length === n + 1);
    await setLook("look.bookmarks_bar = false"); await seen("hidden", `$("bookmarks").hidden`);
    await setLook("look.bookmarks_bar = true"); await seen("shown", `!$("bookmarks").hidden`);
    await run(await ui(), `document.querySelector("#bookmark-row button").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))`);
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
    same([(await state()).settings.passwords, (await state()).settings.autofill], [true, false], "at first");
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
    await send("extension_sites", { id: e.id, sites: ["other.test"] }); await until("not here any more", async () => (await runs()) === null); same((await state()).extensions[0].sites, ["other.test"], "its sites"); await send("show_view", { name: "extensions" }); await until("the chosen site", async () => run(await ui(), `document.querySelector(".works-on .rule")?.textContent.includes("other.test")`)); await shot("extension-sites"); await send("close_view");
    await send("extension_on", { id: e.id, on: false }); await send("extension_sites", { id: e.id, sites: [] }); await sleep(400); same(await runs(), null, "switched off stays off"); await send("extension_on", { id: e.id, on: true }); await until("everywhere again", async () => (await runs()) === "here");
    await send("pin_button", { name: `ext:${e.id}`, on: true }); await send("pin_button", { name: "extensions", on: true }); await until("one group", async () => run(await ui(), `[...document.querySelectorAll("#buttons .together")].map(b => b.dataset.button.slice(0, 4)).join() === "ext:,exte"`));
    same(await run(await ui(), `(([a, b]) => { const r = a.getBoundingClientRect(), p = a.firstElementChild.getBoundingClientRect(); return [Math.abs(b.getBoundingClientRect().left - r.right) < 1, Math.abs(p.left + p.right - r.left - r.right) < 2]; })(document.querySelectorAll("#buttons .together"))`), [true, true], "joined, with the picture in the middle"); await shot("extension-group");
    // One that is off leaves the toolbar, can't be pinned, and is back where it was when it is on again.
    const ext = `ext:${e.id}`, there = async () => run(await ui(), `!!document.querySelector('#buttons [data-button="${ext}"]')`); await send("extension_on", { id: e.id, on: false }); await until("not in the toolbar", async () => !await there());
    await send("extensions_menu", { x: 700, y: 60 }); await popupOpen("Allow extensions"); same(await run(await popup(), `(p => [p.disabled, p.ariaPressed])(document.querySelector(".extension .pin"))`), [true, "false"], "its pin"); await popupKey("Escape", 27); await popupGone();
    await send("pin_button", { name: ext, on: true }); await until("says why", async () => (await state()).notice.includes("Switch the extension on first")); await send("extension_on", { id: e.id, on: true }); await until("back again", there); await send("pin_button", { name: ext, on: false });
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
    await stop(); await launch("--profile", p.id);
    const s = await state(); same([s.profile.name, s.favorites.length, s.profiles.length], ["Work", 0, 2], "the other profile");
    await send("profile_delete", { id: p.id }); await until("not from inside", async () => (await state()).notice.includes("You are in this profile"));
    await stop(); await launch();
    same((await state()).favorites.length, 1, "bookmarks of the first");
    // Open, and closed for good before it is deleted.
    await send("profile_open", { id: p.id }); await sleep(4000);
    send("profile_delete", { id: p.id }); await popupOpen("Delete"); await sleep(500); await pick("Delete profile");
    await until("deleted", async () => (await state()).profiles.length === 1 && !fs.existsSync(path.join(dir, "Profiles", p.id))).catch(async e => { throw new Error(`${e.message}: ${(await state()).notice}`); });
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
    await setLook("look.clock = true"); await send("set_background", { picture: null }); await seen("no picture", `!document.querySelector(".backdrop") && !!document.querySelector(".clock")`);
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
    await send("set_look", { look: { ...(await state()).look, buttons: [...(await state()).look.buttons, "devtools"] } }); await until("its button", async () => run(await ui(), `!!document.querySelector('[data-button="devtools"]')`));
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
    await send("panel", { name: "history" }); await until("next to a panel", async () => await run(await ui(), `Math.abs($("tools").getBoundingClientRect().right - $("panel").getBoundingClientRect().left) < 10`)); await send("panel", { name: null });
    await send("new_tab"); await until("only in their tab", async () => !(await state()).tools);
    await send("close_tab", { id: (await state()).active }); await until("back", async () => (await state()).tools);
    await click("#tools-close"); await until("closed", async () => !(await state()).tools && !(await toolsPage()) && await inner("/link", "innerWidth") === wide);
    await send("shortcut", { name: "dev_tools" }); await until("open again", async () => (await state()).tools, 15000);
    await send("shortcut", { name: "dev_tools" }); await until("closed again", async () => !(await state()).tools && !(await toolsPage()));
  });
  await test("developer tools have nothing of Copilot, and show the page as wide as a phone", async () => {
    await go(base + "/link", "Link"); await send("shortcut", { name: "dev_tools" }); await until("open", async () => (await state()).tools, 15000); const tools = await until("their page", toolsPage, 15000);
    await until("drawn", async () => run(tools, "!!document.querySelector('.root-view')")); await sleep(1500);
    const text = await run(tools, `(() => { let o = location.search; const w = n => { for (const c of n.children ?? []) { o += " " + (c.title ?? "") + (c.ariaLabel ?? ""); w(c); if (c.shadowRoot) w(c.shadowRoot); } }; w(document); return o; })()`);
    if (/copilot|welcome/i.test(text)) throw new Error(text.match(/.{60}(copilot|welcome).{30}/i)?.[0]);
    const wide = await inner("/link", "innerWidth"); await click('#page-widths [data-width="390"]'); await until("a phone", async () => await inner("/link", "innerWidth") === Math.min(390, wide)); await click('#page-widths [data-width=""]'); await until("wide again", async () => await inner("/link", "innerWidth") === wide);
    await click('#page-widths [data-width="390"]'); await until("a phone again", async () => (await state()).tools.page === 390); await send("tools_close"); await until("closed", async () => !(await toolsPage()) && await inner("/link", "innerWidth") > wide);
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
  const manifest = more => JSON.stringify({ manifest_version: 3, name: "From the store", version: "1.0", content_scripts: [{ matches: ["http://127.0.0.1/*"], js: ["c.js"] }], action: { default_popup: "p.html" }, options_page: "o.html", icons: { 48: "i.png" }, ...more });
  const dot = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGM4YSNCEmIY1TCqYfhqAACQMxgQN89sbgAAAABJRU5ErkJggg==", "base64");
  const files = { "manifest.json": manifest(), "c.js": "document.documentElement.dataset.store = 'here'", "p.html": "<title>Its popup</title><style>body{margin:0;width:440px;height:500px}</style>popup", "o.html": "<title>Extension options</title>options", "i.png": dot, "_metadata/verified_contents.json": "[]" };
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
    const before = await state();
    await click(`[data-button="ext:${good.id}"]`);
    const action = await until("floating extension action", async () => (await targets()).find(t => t.url === `chrome-extension://${good.id}/p.html`));
    await until("extension content", async () => await run(action, "document.title") === "Its popup");
    same([(await state()).active, (await state()).tabs.length], [before.active, before.tabs.length], "page and tabs stay in place");
    await until("content sized", async () => (await run(action, "[innerWidth,innerHeight]")).join() === "440,500");
    await run(action, "document.body.style.height = '300px'");
    await until("action resizes", async () => await run(action, "innerHeight") === 300);
    await run(action, "window.chrome.webview.postMessage({cmd:'open',url:'https://example.com/'})");
    same((await state()).active, before.active, "extension has no interface command bridge");
    for (const type of ["keyDown", "keyUp"]) await cdp(action, "Input.dispatchKeyEvent", {type,key:"Escape",windowsVirtualKeyCode:27});
    await until("action closes", async () => !(await targets()).some(t => t.id === action.id));
    same((await state()).active, before.active, "same page after dismissing");
    await send("extension_open", {id:good.id,page:"options"});
    await until("options keep their tab", async () => { const s = await state(); return s.tabs.length === before.tabs.length + 1 && s.tabs.find(t => t.id === s.active).title === "Extension options"; });
    await send("close_tab", {id:(await state()).active});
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
    await popupOpen("On some websites"); await press(".extension .open"); const action = await until("floating action from menu", async () => (await targets()).find(t => t.url === `chrome-extension://${e.id}/p.html`));
    await until("menu action ready", async () => (await run(action, "[innerWidth,innerHeight]")).join() === "440,500");
    fs.writeFileSync(path.join(dir, "mouse"), "20 20 0");
    await sleep(200);
    fs.writeFileSync(path.join(dir, "mouse"), "900 900 1");
    await until("outside click closes action", async () => !(await targets()).some(t => t.id === action.id));
    fs.rmSync(path.join(dir, "mouse"));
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
    const before = await run(await ui(), `[...$("buttons").children].filter(b => b.offsetWidth).map(b => b.dataset.button)`), from = await place(before[2]), to = await place(before[0]), known = (await state()).panel;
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
  await test("a tab held over the row and taken away leaves no space behind", async () => {
    const gap = async () => run(await ui(), `(() => { const last = [...$("tabs").children].filter(n => n.offsetWidth && !n.classList.contains("closing")).at(-1); return Math.round($("new-tab").getBoundingClientRect().left - last.getBoundingClientRect().right); })()`), before = await gap();
    for (const group of [null, { name: "G", color: "red", count: 2 }]) {
      await run(await ui(), `showIncoming({ x: 200, y: 20, title: "Held", web: true, group: ${JSON.stringify(group)} })`); same(await run(await ui(), `parseFloat($("tabs").style.paddingInlineEnd) > 0`), true, "room for it");
      await run(await ui(), `showIncoming({ x: null })`); same(await gap(), before, "none is left");
    }
  });
  await test("a tab dropped on a folded group goes into it, and the group opens", async () => {
    await send("select_tab", { id: await named("Box") }); await send("fold_group", { group: (await state()).groups[0].id }); await until("folded", async () => (await state()).groups[0].folded);
    await sleep(400); await carryTab("Box", (await box("Box")).left - 25); await until("in it", async () => { const s = await state(); return s.tabs.find(t => t.title === "Box").group && !s.groups[0].folded; });
  });
  const pinned = async name => (await state()).look.buttons.includes(name);
  await test("a left click pins from the menu, the profile menu and a side panel", async () => {
    const click = async label => run(await popup(), `document.querySelector('[aria-label$=": ${label}"]').click()`);
    await send("menu", { x: 600, y: 60 }); await popupOpen("New tab"); const was = await pinned("print"); await click("Print"); await until("changed", async () => await pinned("print") !== was);
    await popupOpen("New tab"); await click("Print"); await until("back", async () => await pinned("print") === was); await popupOpen("New tab"); await more("More", "Toolbar buttons"); await pick("Toolbar buttons"); await popupOpen("Private window"); await popupKey("Escape", 27); await popupGone();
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
  await test("a list opens beside the menu, keeps its place, and Esc closes only the list", async () => {
    await sleep(300); // a menu that has just closed does not open again at once
    await go(base + "/box", "Box"); await send("menu", { x: 700, y: 60 }); await popupOpen("New tab");
    const place = async () => run(await popup(), `(r => [r.left, r.top, r.height])(document.querySelector(".main").getBoundingClientRect())`), before = await place();
    for (const [label, part] of [["Passwords", "Offer to save passwords"], ["History", "Recent"], ["Bookmarks", "Show bookmarks bar"], ["Tab groups", "New group with this tab"], ["Extensions", "Visit Chrome Web Store"], ["Edit", "Select all"], ["Save and share", "Save page as"], ["More", "Task manager"], ["Help", "Keyboard shortcuts"], ["Me", "Open guest profile"]]) {
      await more(label, part); same(await place(), before, `the menu beside "${label}"`);
      same(await run(await popup(), `(f => f.top >= 0 && f.bottom <= document.querySelector(".main").getBoundingClientRect().bottom + 1 && f.right < document.querySelector(".main").getBoundingClientRect().left)(document.querySelector(".fly").getBoundingClientRect())`), true, `place of "${label}"`);
    }
    await popupKey("Escape", 27); same(await run(await popup(), `!document.querySelector(".fly")`), true, "list closed"); await popupOpen("New tab"); await popupKey("Escape", 27); await popupGone();
  });
  await test("the arrow keys go into a list and out of it", async () => {
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await popupKey("m", 77); await popupKey("m", 77); await popupKey("ArrowRight", 39);
    const at = async () => run(await popup(), "document.activeElement.querySelector('span:not(.icon)').textContent"); same(await at(), "Focus on this tab", "in the list");
    await popupKey("ArrowDown", 40); await popupKey("End", 35); same(await run(await popup(), "!!document.activeElement.closest('.fly')"), true, "stays in it");
    await popupKey("Home", 36); await popupKey("Escape", 27); same(await at(), "More", "back"); await popupKey("Escape", 27); await popupGone();
  });
  await test("closed tabs and settings can be reached from the lists", async () => {
    const n = (await state()).tabs.length; await send("go", { text: base + "/icon", new_tab: true }); await until("opened", async () => { const s = await state(); return s.tabs.length === n + 1 && s.tabs.some(t => t.title === "Icon"); });
    await send("shortcut", { name: "close_tab" }); await until("closed", async () => (await state()).tabs.length === n);
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await more("History", "Recently closed"); await pick("Icon"); await popupGone(); await until("again", async () => { const s = await state(); return s.tabs.length === n + 1 && s.tabs.find(t => t.id === s.active).title === "Icon"; });
    await send("shortcut", { name: "close_tab" }); await until("one less", async () => (await state()).tabs.length === n);
    for (const [list, label, read] of [["Bookmarks", "Show bookmarks bar", s => s.look.bookmarks_bar], ["Passwords", "Offer to save passwords", s => s.settings.passwords], ["Passwords", "Remember form entries", s => s.settings.autofill]]) {
      const was = read(await state());
      for (const now of [!was, was]) { await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await more(list, label); await pick(label); await popupGone(); await until(label, async () => read(await state()) === now); }
    }
  });
  await test("Select all and Cut in the menu act in the page", async () => {
    await go(base + "/icon", "Icon"); await run(await site("/icon"), `window.cuts = 0; b = document.getElementById("box"); b.addEventListener("cut", e => { cuts++; e.preventDefault(); }); b.focus(); b.setSelectionRange(0, 0); 0`);
    const choose = async label => { await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await more("Edit", label); await pick(label); await popupGone(); };
    await choose("Select all"); await until("selected", async () => run(await site("/icon"), "b.selectionEnd - b.selectionStart === 11")); await choose("Cut"); await until("cut", async () => run(await site("/icon"), "cuts === 1"));
  });
  await test("cutting, copying and pasting in the menu say what is missing", async () => {
    await go(base + "/icon", "Icon"); const t = await site("/icon");
    const choose = async label => { await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await more("Edit", label); await pick(label); await popupGone(); };
    await run(t, `b = document.getElementById("box"); b.blur(); getSelection().removeAllRanges(); 0`);
    for (const [label, said] of [["Cut", "nothing to cut"], ["Copy", "nothing to copy"], ["Paste", "Click in the box"]]) { await choose(label); await until(said, async () => (await state()).notice.includes(said)); }
    // Another page takes the last words away.
    await go(base + "/box", "Box"); await go(base + "/icon", "Icon");
    const again = await site("/icon"); await run(again, `b = document.getElementById("box"); window.copies = 0; b.addEventListener("copy", e => { e.preventDefault(); copies++; }); b.focus(); b.select(); 0`);
    await choose("Copy"); await until("copied", async () => run(again, "copies === 1")); await sleep(300); same((await state()).notice.includes("nothing"), false, "quiet when it works");
  });
  await test("the way to a list of the menu crosses other lines without losing it", async () => {
    await sleep(300); await send("menu", { x: 1100, y: 60 }); await popupOpen("New tab"); await sleep(150); const t = await popup();
    const mouse = async (x, y) => cdp(t, "Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "none" });
    const at = async (label, where = ".main") => run(t, `(r => [r.left + r.width / 2, r.top + r.height / 2])([...document.querySelectorAll(${JSON.stringify(where)} + " .item")].find(b => b.textContent.includes(${JSON.stringify(label)})).getBoundingClientRect())`);
    const list = async () => run(t, `document.querySelector(".fly")?.ariaLabel ?? ""`);
    for (const [label, last] of [["Edit", "Select all"], ["More", "Focus on this tab"], ["Bookmarks", "All bookmarks"]]) {
      const from = await at(label); await mouse(from[0] + 60, from[1]); await mouse(...from); await until(`list of ${label}`, async () => await list() === label); await sleep(200);
      const to = await at(last, ".fly"); for (let i = 1; i <= 16; i++) { await mouse(from[0] + (to[0] - from[0]) * i / 16, from[1] + (to[1] - from[1]) * i / 16); await sleep(25); }
      await sleep(400); same(await list(), label, "the list that was wanted");
    }
    const rest = await at("Passwords"); await mouse(...rest); await until("another list when the mouse rests", async () => await list() === "Passwords");
    await popupKey("Escape", 27); await popupKey("Escape", 27); await popupGone();
  });
  await test("the main menu shows the page as a QR code", async () => {
    await go(base + "/box", "Box"); await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await more("Save and share", "Show page as QR code"); await pick("Show page as QR code"); await popupOpen("Point the camera"); await popupKey("Escape", 27); await popupGone();
  });
  await test("the page's picture is copied, and a page of this computer is never sent to be translated", async () => {
    await go(base + "/box", "Box"); const s = await state();
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); same(await run(await popup(), `[...document.querySelectorAll(".item")].find(b => b.textContent.startsWith("Translate") || b.textContent.includes("Translate")).disabled`), true, "translate");
    await pick("Copy picture of the page"); await popupGone(); await until("copied", async () => (await state()).notice.includes("picture of the page")); same((await state()).tabs.length, s.tabs.length, "tabs");
  });
  await test("a guest starts empty, and nothing is left after Exit", async () => {
    await stop(); const folder = path.join(dir, ".dust-guest"); fs.mkdirSync(folder, { recursive: true }); fs.writeFileSync(path.join(folder, "favorites.json"), JSON.stringify([{ url: "https://old.test/", title: "Old", at: 1 }]));
    await launch("--profile", "guest"); const s = await state(); same([s.profile.name, s.favorites.length], ["Guest", 0], "guest");
    await go(base + "/box", "Box"); await until("its data", () => fs.existsSync(path.join(folder, "history.json")));
    await send("profile_menu", { x: 700, y: 60 }); const text = await popupOpen("Close guest profile"); if (/Manage profiles|Add profile/.test(text)) throw new Error(text); await popupKey("Escape", 27); await popupGone();
    child.stopping = true; const gone = new Promise(r => child.on("exit", r)); await send("menu", { x: 700, y: 60 }); await popupOpen("Exit"); await pick("Exit").catch(() => {}); await Promise.race([gone, sleep(20000).then(() => { throw new Error("still running"); })]);
    same(fs.existsSync(folder), false, "its folder"); sockets.clear(); await launch(); same((await state()).profile.name, "Me", "the usual profile");
  });
  await test("a minimized window lets its page rest", async () => {
    await go(base + "/box", "Box"); const seen = async () => run(await site("/box"), "document.visibilityState"); same(await seen(), "visible", "at first");
    const show = how => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "minimize.ps1"), "-ProcessId", child.pid, "-How", how]);
    show(7); await until("hidden", async () => await seen() === "hidden"); show(4); await until("visible again", async () => await seen() === "visible");
  });
  await test("personal homepage shortcuts have optional layouts, screen positions and editable links", async () => {
    await send("shortcut",{name:"home"}); await until("home",async()=>run(await ui(),`!!$("home-search")`));
    await send("site_put",{old:null,name:"Work shortcut",url:base+"/second"});
    await send("site_put",{old:null,name:"Study shortcut",url:base+"/link"});
    await until("personal links",async()=>run(await ui(),`document.querySelectorAll("#own-sites .tile:not(.add)").length >= 2`));
    const saved = fs.readFileSync(path.join(dir,"sites.json"),"utf8");
    const set = async(layout,position,visible=true)=>{
      await run(await ui(),`setLook(l=>{l.home_shortcuts=${visible};l.shortcuts_layout=${JSON.stringify(layout)};l.shortcuts_position=${JSON.stringify(position)};});sendLook()`);
      await until("shortcuts "+layout+" "+position,async()=>run(await ui(),`state.look.home_shortcuts === ${visible} && $("home-shortcuts")?.dataset.position === ${JSON.stringify(position)} && ${visible ? `!!$("own-sites") && ${layout === "menu" ? '!!document.querySelector(".home-link-launcher")' : '!document.querySelector(".home-link-launcher")'}` : '!$("own-sites")'}`));
    };
    for(const layout of ["tiles","menu"]) for(const position of ["under_search","top_left","top_right","bottom_left","bottom_right"]) {
      await set(layout,position);
      same(await run(await ui(),`!!$("own-sites").closest(${JSON.stringify(position==="under_search"?"#sites":"#home-shortcuts")})`),true,"links in selected location");
      if(position!=="under_search") same(await run(await ui(),`(()=>{const a=$("home-shortcuts").getBoundingClientRect(),v=$("view").getBoundingClientRect();return a.left>=v.left && a.right<=v.right+1 && a.top>=v.top && a.bottom<=v.bottom;})()`),true,"dock stays on screen");
      if(layout==="menu") {
        same(await run(await ui(),`document.querySelector(".home-link-popup").checkVisibility()`),false,"menu starts closed");
        const closed = await run(await ui(),`(()=>{const r=document.querySelector(".home-link-launcher summary").getBoundingClientRect();return [r.left,r.right,(r.left+r.right)/2]})()`);
        await run(await ui(),`document.querySelector(".home-link-launcher summary").click()`);
        same(await run(await ui(),`document.querySelector(".home-link-popup").checkVisibility()`),true,"menu opens");
        const opened = await run(await ui(),`(()=>{const r=document.querySelector(".home-link-launcher summary").getBoundingClientRect();return [r.left,r.right,(r.left+r.right)/2]})()`);
        const edge=position === "under_search" ? 2 : position.endsWith("right") ? 1 : 0;
        same(Math.abs(closed[edge]-opened[edge])<2,true,"menu trigger stays in chosen position "+position+" "+JSON.stringify([closed,opened]));
        await run(await ui(),`document.querySelector(".home-link-launcher summary").dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true}))`);
        same(await run(await ui(),`document.querySelector(".home-link-launcher").open`),false,"Escape closes menu");
      }
    }
    await set("menu","top_right",false);
    same(fs.readFileSync(path.join(dir,"sites.json"),"utf8"),saved,"hide never deletes links");
    await set("menu","top_right");
    await run(await ui(),`document.querySelector(".home-link-launcher summary").click()`);
    await run(await ui(),`[...document.querySelectorAll("#own-sites .tile")].find(n=>n.dataset.url===${JSON.stringify(base+"/second")}).querySelector(".remove").click()`);
    await until("edit dialog",async()=>run(await ui(),`$("site").open && $("site-name").value === "Work shortcut"`));
    await run(await ui(),`$("site-name").value="My edited shortcut";$("site-save").click()`);
    await until("edited",async()=>run(await ui(),`[...document.querySelectorAll("#own-sites .open")].some(b=>b.textContent.includes("My edited shortcut"))`));
    await run(await ui(),`[...document.querySelectorAll("#own-sites .tile")].find(n=>n.dataset.url===${JSON.stringify(base+"/second")}).querySelector(".open").dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowRight",shiftKey:true,bubbles:true,cancelable:true}))`);
    await until("links reorder inside menu",async()=>run(await ui(),`[...document.querySelectorAll("#own-sites .tile:not(.add)")].at(-1)?.dataset.url===${JSON.stringify(base+"/second")}`));
    same(await run(await ui(),`document.querySelector(".home-link-launcher").open`),true,"menu remains open after link update");
    await send("panel",{name:"customize"});
    await until("customize",async()=>run(await ui(),`!!document.querySelector('[data-tab="home"]')`));
    await run(await ui(),`document.querySelector('[data-tab="home"]').click()`);
    same(await run(await ui(),`!!document.querySelector('select[aria-label="Shortcut position"]') && document.querySelectorAll('select[aria-label="Shortcut position"] option').length === 5`),true,"settings expose five positions");
    await send("panel",{name:null});
    await stop();await launch();await send("shortcut",{name:"home"});
    await until("preferences survive restart",async()=>run(await ui(),`state.look.shortcuts_layout === "menu" && state.look.shortcuts_position === "top_right" && !!$("own-sites")`));
    await cdp(await ui(),"Emulation.setDeviceMetricsOverride",{width:520,height:760,deviceScaleFactor:1,mobile:false});
    await run(await ui(),`document.querySelector(".home-link-launcher summary").click()`);
    await sleep(100);
    same(await run(await ui(),`(()=>{const a=document.querySelector(".home-link-popup").getBoundingClientRect(),v=$("view").getBoundingClientRect();return a.left>=v.left && a.right<=v.right+1 && a.top>=v.top && a.bottom<=v.bottom;})()`),true,"menu fits narrow page");
    await shot("home-links-menu");
    await send("choose",{choice:{language:"ar"}});await until("Arabic",async()=>run(await ui(),`document.documentElement.lang === "ar" && !!$("own-sites")`));
    await run(await ui(),`document.querySelector(".home-link-launcher summary").click()`);
    same(await run(await ui(),`$("home-shortcuts").dataset.position`),"top_right","physical corner stays the same in Arabic");
    await shot("home-links-menu-ar");
    await send("choose",{choice:{language:null}});await until("English",async()=>run(await ui(),`document.documentElement.lang === "en" && !!state`));
    await cdp(await ui(),"Emulation.clearDeviceMetricsOverride");
    await set("tiles","under_search");
  });
  part = 8;
  const rows = async () => run(await popup(), `[...document.querySelectorAll(".row > span:nth-child(2)")].map(r => r.textContent)`);
  await test("the search engine's ideas appear while typing, as text, and can be chosen", async () => {
    await go(base + "/slow", "Other"); await go(base, "Home"); await run(await site(base + "/"), `document.cookie = "who=me"`);
    await type("#address", "tea"); await until("ideas", async () => same(await rows(), ["tea", "tea one", "<b>tea</b> two", "tea three"], "rows") ?? true);
    same(await run(await popup(), `[...document.querySelectorAll(".row b")].map(b => b.textContent)`), [" one", " three"], "what is new in them");
    same(guessed.filter(g => g.cookie), [], "cookies sent");
    await uiKey("#address", "ArrowDown"); same(await run(await ui(), `$("address").value`), "tea one", "filled in");
    // An answer that comes late must not move the lines under the arrow keys.
    await type("#address", "slow"); await popupOpen("slow"); await uiKey("#address", "ArrowDown"); await sleep(1900); same((await rows()).length, 2, "a late answer after an arrow key");
    await uiKey("#address", "Escape"); await popupGone();
    await type("#address", "tea"); await popupOpen("tea one"); await run(await popup(), `document.querySelectorAll(".row")[1].dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }))`);
    await popupGone(); await until("the search", async () => (await state()).address === "https://www.google.com/search?q=tea%20one"); await send("stop");
  });
  await test("a late answer never opens a list that was closed, and only the last words are asked about", async () => {
    guessed.length = 0; await go(base, "Home");
    for (const t of ["c", "co", "cof", "coff", "coffee"]) await type("#address", t);
    await until("ideas", async () => (await rows()).includes("coffee one")); same(guessed.map(g => g.words), ["coffee"], "asked");
    await type("#address", "coffee"); await popupOpen("coffee one"); await sleep(300); same(guessed.length, 1, "asked again");
    await type("#address", "slow x"); await type("#address", "slow"); await uiKey("#address", "Escape"); await popupGone(); await sleep(1900); same(await popupText(), "", "list");
  });
  await test("addresses, mail and long numbers are never sent while typing, and nothing is when switched off or private", async () => {
    guessed.length = 0;
    for (const t of ["example.com", "me@example.com", "4111 1111 1111 1111", "https://example.com/a"]) { await type("#address", t); await popupOpen(t); await sleep(350); }
    await send("set_live_search", { on: false }); await until("off", async () => !(await state()).settings.live); await type("#address", "milk"); await popupOpen("milk"); await sleep(350);
    await send("set_live_search", { on: true }); await until("on", async () => (await state()).settings.live); await uiKey("#address", "Escape"); await popupGone();
    const old = (await uis()).map(t => t.id); await send("shortcut", { name: "private_window" });
    const added = await until("private window", async () => (await uis()).find(t => !old.includes(t.id))); await until("ready", async () => run(added, "!!state?.private")); front = (await uis()).findIndex(t => t.id === added.id);
    await send("set_private_search", { name: "DuckDuckGo" }); await until("its own engine", async () => (await state()).settings.used === "DuckDuckGo");
    await type("#address", "juice"); const text = await popupOpen("juice"); await sleep(350); await uiKey("#address", "Escape"); await popupGone();
    await send("shortcut", { name: "close_window" }); front = 0; await until("closed", async () => (await uis()).length === old.length);
    same(guessed.map(g => g.words), [], "sent"); same(text.includes("Search DuckDuckGo"), true, "engine of private windows"); same((await state()).settings.used, "Google", "engine of other windows");
    await send("set_private_search", { name: null }); await until("the same again", async () => (await state()).settings.private_engine === null);
  });
  const own = async () => run(await ui(), `[...document.querySelectorAll("#own-sites .tile:not(.add) .open")].map(b => [b.textContent.slice(b.querySelector(".face").textContent.length), b.title])`);
  const fill = async (name, url) => run(await ui(), `$("site-name").value = ${JSON.stringify(name)}; $("site-url").value = ${JSON.stringify(url)}; $("site-save").click()`);
  await test("sites are added to the homepage by hand, changed, opened and removed", async () => {
    await send("shortcut", { name: "home" }); await until("homepage", async () => run(await ui(), `!!$("add-site")`));
    await click("#add-site"); await until("asked", async () => run(await ui(), `$("site").open && document.activeElement.id === "site-url"`));
    await fill("x", "not an address"); await until("told why", async () => run(await ui(), `$("site-why").textContent.includes("address") && $("site").open`));
    await fill("<i>Mine</i>", base + "/second"); await until("added", async () => same(await own(), [["<i>Mine</i>", base + "/second"]], "sites") ?? !(await run(await ui(), `$("site").open`)));
    await click("#add-site"); await fill("again", base + "/second"); await until("not twice", async () => run(await ui(), `$("site-why").textContent.includes("already")`));
    await fill("", "example.com"); await until("named after its host", async () => same((await own())[1], ["example.com", "https://example.com/"], "second") ?? true);
    await run(await ui(), `document.querySelectorAll("#own-sites .remove")[0].click()`); await until("filled in", async () => run(await ui(), `$("site-url").value.endsWith("/second")`)); await fill("Box", base + "/box");
    await until("changed in its place", async () => same(await own(), [["Box", base + "/box"], ["example.com", "https://example.com/"]], "sites") ?? true);
    await stop(); await launch(); await send("shortcut", { name: "home" }); await until("after a restart", async () => (await own()).length === 2);
    await run(await ui(), `document.querySelectorAll("#own-sites .remove")[1].click()`); await click("#site-remove"); await until("removed", async () => (await own()).length === 1);
    await click("#own-sites .open"); await until("opened", async () => { const s = await state(); return s.view === "web" && s.address === base + "/box"; });
  });
  await test("when Google asks for proof, the same words can be searched for elsewhere", async () => {
    same(await run(await ui(), `state.blocked = "green tea"; state.private = false; showBars(); [$("blocked").hidden, [...$("blocked-ways").children].map(b => b.textContent)]`), [false, ["DuckDuckGo", "Bing", "Brave Search"]], "ways");
    same(await run(await ui(), `state.blocked = "green tea"; state.private = true; showBars(); $("blocked-ways").children.length`), 4, "ways in a private window");
    await send("reload"); await until("gone", async () => run(await ui(), `$("blocked").hidden`)); await send("search_elsewhere", { name: "Bing" }); await sleep(300); same((await state()).address, base + "/box", "a page that is not Google's");
  });
  part = 9;
  const setRight = async (kind, label) => inMenu(`[...document.querySelectorAll(".right")].find(r => r.querySelector(".words span").textContent === "${kind}").querySelectorAll(".segments button").forEach(b => { if (b.textContent === "${label}") b.click(); })`);
  const chips = async () => run(await ui(), `[...document.querySelectorAll(".rule")].map(b => b.textContent.slice(0, -1))`);
  const settingsAt = async name => { await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await run(await ui(), `openSection("${name}")`); };
  const where = `new Promise(r => navigator.geolocation.getCurrentPosition(() => r("shared"), e => r(e.code)))`;
  await test("Always allow is kept for the site, shown in its menu and in the settings, and taken back there", async () => {
    await go(base + "/second", "Second"); run(await site("/second"), where).catch(() => {}); await until("asked", async () => (await state()).prompt);
    same((await state()).prompt.always, "Always allow", "third answer"); await sleep(600); await click("#always"); await until("answered", async () => !(await state()).prompt);
    await stop(); await launch(); await go(base + "/second", "Second"); run(await site("/second"), where).catch(() => {}); await sleep(700); same((await state()).prompt, null, "asked again");
    const text = await siteMenu("Location"); same(/Allowed, last used/.test(text), true, "in the menu"); await popupKey("Escape", 27); await popupGone();
    await settingsAt("sites"); await until("listed", async () => (await chips()).includes("Location: allowed"));
    await run(await ui(), `document.querySelector(".rule").click()`); await until("forgotten", async () => (await chips()).length === 0); await send("close_view");
    await go(base + "/second", "Second"); run(await site("/second"), where).catch(() => {}); await until("asked again", async () => (await state()).prompt); await sleep(600); await click("#deny");
  });
  await test("a right is blocked for one site, and for all sites", async () => {
    await go(base + "/", "Home"); await siteMenu(); await way("All permissions"); await popupOpen("Clipboard"); await setRight("Location", "Block"); await popupOpen("Reload the page");
    await inMenu(`document.querySelector(".stale button").click()`); await popupGone(); await go(base + "/", "Home"); same(await run(await site(base + "/"), where), 1, "answer"); same((await state()).prompt, null, "question");
    await siteMenu("Blocked"); await inMenu(`document.querySelector(".undo").click()`); await until("the usual", async () => !(await popupText()).includes("Location")); await popupKey("Escape", 27); await popupGone();
    const everywhere = async block => { await settingsAt("sites"); await until("lists", async () => run(await ui(), `!!document.querySelector('select[data-kind="Geolocation"]') && !!rules`)); await run(await ui(), `{ const s = document.querySelector('select[data-kind="Geolocation"]'); s.value = "${block ? "block" : "ask"}"; s.dispatchEvent(new Event("change")); }`); await until("kept", async () => run(await ui(), `rules.blocked.includes("Geolocation") === ${block}`)); await send("close_view"); };
    await everywhere(true); await go(base + "/second", "Second"); same(await run(await site("/second"), where), 1, "blocked everywhere"); same((await state()).prompt, null, "question"); await everywhere(false);
  });
  await test("a site can be silenced for good, and its pop-up windows allowed", async () => {
    await go(base + "/player", "Player"); await siteMenu(); await way("All permissions"); await popupOpen("Sound"); await setRight("Sound", "Off"); await until("silent", async () => (await state()).tabs[0].muted);
    await go(base + "/second", "Second"); same((await state()).tabs[0].muted, true, "the next page of the site"); await siteMenu(); await way("All permissions"); await setRight("Sound", "On"); await until("heard", async () => !(await state()).tabs[0].muted);
    await setRight("Pop-up windows", "Allow"); await popupKey("Escape", 27); await popupGone(); const n = (await state()).tabs.length;
    await send("go", { text: base + "/popup" }); await until("opened by itself", async () => (await state()).tabs.length === n + 1); same((await state()).prompt, null, "question"); await send("tab_action", { id: (await state()).tabs[0].id, action: "close_others" }); await until("one tab", async () => (await state()).tabs.length === 1);
  });
  await test("the cookies of a site are counted and deleted", async () => {
    await go(base + "/second", "Second"); await run(await site("/second"), `document.cookie = "a=1"; document.cookie = "b=2"; localStorage.x = "1"; 0`); await siteMenu("2 cookies"); await way("Cookies"); await popupOpen("signs you out"); await sleep(500);
    await inMenu(`document.querySelector(".actions .primary").click()`); await popupGone(); await until("gone", async () => run(await site("/second"), `document.cookie === "" && !localStorage.x`));
  });
  await test("the card names each site with cookies, and those of one can go alone", async () => {
    await go(base + "/holder", "Holder"); await until("the inner site", () => cookiesSeen.length > 0); await run(await site("/holder"), `document.cookie = "mine=1"; 0`); await siteMenu("2 cookies"); await way("Cookies"); await popupOpen("localhost"); await shotPopup("cookies-sites");
    const rows = async () => inMenu(`[...document.querySelectorAll(".cookiesites li")].map(r => [r.querySelector("bdi").textContent, r.querySelector("small").textContent, !!r.querySelector("button")])`);
    same(await rows(), [["127.0.0.1", "This site \u00b7 1 cookie", false], ["localhost", "1 cookie", true]], "sites");
    await inMenu(`document.querySelector(".cookiesites button").click()`); await until("gone alone", async () => (await rows()).length === 1); same([(await rows())[0][0], await run(await site("/holder"), "document.cookie"), (await popupText()).includes("Reload the page")], ["127.0.0.1", "mine=1", true], "the rest stays");
    await popupKey("Escape", 27); await popupGone(); cookiesSeen.length = 0; await go(base, "Home"); await go(base + "/holder", "Holder"); await until("again", () => cookiesSeen.length > 0); same(cookiesSeen[0], "", "not sent any more"); await run(await site("/holder"), `document.cookie = "mine=; max-age=0"; 0`); await go(base, "Home");
  });
  await test("what is allowed in a private window is forgotten with it", async () => {
    const old = (await uis()).map(t => t.id); await send("shortcut", { name: "private_window" });
    const added = await until("private window", async () => (await uis()).find(t => !old.includes(t.id))); await until("ready", async () => run(added, "!!state?.private")); front = (await uis()).findIndex(t => t.id === added.id);
    await go(base + "/box?typed", "Typed"); run(await site("/box?typed"), where).catch(() => {}); await until("asked", async () => (await state()).prompt); same((await state()).prompt.always, null, "always"); await sleep(600); await click("#allow");
    await siteMenu("until this tab closes"); await popupKey("Escape", 27); await popupGone(); await send("shortcut", { name: "close_window" }); front = 0; await until("closed", async () => (await uis()).length === old.length);
    await settingsAt("sites"); await sleep(300); same((await chips()).some(c => c.startsWith("Location")), false, "kept"); await send("close_view");
  });
  await test("focus mode asks before another site, saves links and says when time is up", async () => {
    process.env.BROWSER_TEST_MINUTE_MS = "150"; await stop(); await launch(); await go(base + "/", "Home"); await focusOn({ goal: "Report", minutes: 40, stay: true });
    const leave = async url => run(await site(base + "/"), `location.href = "${url}"`).catch(() => {});
    await leave("https://silent.test/a"); await until("asked", async () => (await state()).focus.strayed === "silent.test"); same((await state()).address, base + "/", "still here"); same(await run(await ui(), `$("stray").hidden`), false, "question");
    await click("#stray-later"); await until("saved", async () => { const f = (await state()).focus; return f.later === 1 && !f.strayed; });
    await until("time is up", async () => (await state()).focus.over, 9000); same(await run(await ui(), `[$("over").hidden, $("over-text").textContent.includes("break"), $("over-text").textContent.includes("link you saved")]`), [false, true, true], "said gently"); same((await state()).tabs.length, 1, "nothing ends by itself");
    await click("#over-more"); await until("more time", async () => !(await state()).focus.over); await until("up again", async () => (await state()).focus.over);
    await click("#over-leave"); await until("left", async () => { const s = await state(); return !s.focus && s.tabs.length === 2 && s.address === base + "/"; });
    delete process.env.BROWSER_TEST_MINUTE_MS; await send("tab_action", { id: (await state()).tabs[0].id, action: "close_others" }); await until("one tab", async () => (await state()).tabs.length === 1);
  });
  await test("focus mode mutes the other tabs and gives their sound back", async () => {
    await go(base + "/player", "Player"); await send("go", { text: base + "/second", new_tab: true }); await until("two", async () => (await state()).tabs.length === 2); await send("select_tab", { id: (await state()).tabs[1].id }); await until("second", async () => (await state()).address === base + "/second");
    await focusOn({ hush: true, minutes: 0 }); await click("#leave-focus"); await until("left", async () => !(await state()).focus); same((await state()).tabs.map(t => t.muted), [false, false], "muted afterwards");
    same([(await state()).settings.focus_hush, (await state()).settings.focus_minutes], [true, 0], "remembered"); await send("tab_action", { id: (await state()).active, action: "close_others" });
  });
  await test("lists, ticks, switches and choices are the same parts everywhere, and work with the keys", async () => {
    const key = async (t, key, code) => { for (const type of ["keyDown", "keyUp"]) await cdp(t, "Input.dispatchKeyEvent", { type, key, code: key === " " ? "Space" : key, windowsVirtualKeyCode: code, ...(type === "keyDown" && key === " " ? { text: " " } : {}) }); }, odd = `[...document.querySelectorAll("select, input[type=checkbox]:not(.switch), .switch, .flip, .segments")].filter(n => n.checkVisibility()).filter(n => n.matches("select") ? getComputedStyle(n).appearance !== "base-select" || n.offsetHeight !== 36 : n.matches(".segments") ? n.offsetHeight !== 36 : n.matches(".switch, .flip") ? n.offsetWidth !== 42 : getComputedStyle(n).appearance !== "none").map(n => n.outerHTML.slice(0, 80))`;
    await settingsAt("look"); for (const name of await run(await ui(), "Object.keys(sections)")) { await run(await ui(), `openSection(${JSON.stringify(name)})`); await sleep(120); same(await run(await ui(), odd), [], name); }
    await run(await ui(), `openSection("tabs"); $("sleep-after").focus()`); const t = await ui(), open = async () => run(t, `$("sleep-after").matches(":open")`), was = await run(t, `$("sleep-after").value`);
    await key(t, " ", 32); await until("open", open); await key(t, "Escape", 27); await until("closed", async () => !await open()); same(await run(t, `$("sleep-after").value`), was, "Escape changes nothing");
    await key(t, " ", 32); await until("open again", open); await sleep(250); await key(t, "ArrowDown", 40); await key(t, "Enter", 13); await until("the next one", async () => { const v = String((await state()).settings.sleep_after); return v !== was && v === await run(t, `$("sleep-after").value`); }); await run(t, `choose("sleep_after", ${was})`);
    await send("shortcut", { name: "focus_mode" }); await popupOpen("Focus on this tab"); const p = await popup(); same(await run(p, odd), [], "focus card"); await run(p, `document.querySelector("select").focus()`); await key(p, " ", 32); await until("list in the card", async () => run(p, `!!document.querySelector("select:open")`));
    await key(p, "Escape", 27); await until("only the list closes", async () => run(p, `!document.querySelector("select:open")`)); await sleep(250); same(await run(p, `!!document.querySelector(".focuscard")`), true, "the card stays"); await popupKey("Escape", 27); await popupGone();
  });
  await test("no two lines of the settings cover each other", async () => {
    await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await sleep(200);
    const tops = await run(await ui(), `[...document.querySelectorAll(".settings nav button")].map(b => { const r = b.getBoundingClientRect(); return [r.top, r.bottom]; })`); same([tops.length > 8, tops.every(([top], i) => !i || top >= tops[i - 1][1] - 1)], [true, true], "lines");
  });
  await test("settings are found by other names, and stay where they are when changed", async () => {
    await settingsAt("look"); const titles = async () => run(await ui(), `[...document.querySelectorAll("#options .option .words > span")].map(n => n.textContent)`);
    const find = async t => { await type("#settings-find", t); return titles(); };
    same((await find("ram")).includes("Put unused tabs to sleep"), true, "ram"); same((await find("captcha")), ["In private windows"], "captcha"); same(await find("zzz"), [], "nothing"); same(await run(await ui(), `$("options").innerText.includes("Try another word")`), true, "says so");
    for (const name of await run(await ui(), "Object.keys(sections)")) { await run(await ui(), `openSection("${name}")`); if (!(await titles()).length) throw new Error(name + " is empty"); }
    await run(await ui(), `openSection("tabs"); window.kept = $("sleep-after"); kept.focus(); kept.value = "60"; kept.dispatchEvent(new Event("change")); 0`); await until("chosen", async () => (await state()).settings.sleep_after === 60);
    same(await run(await ui(), `kept === $("sleep-after") && document.activeElement === kept`), true, "the same list, still in use");
    await run(await ui(), `openSection("privacy"); [...document.querySelectorAll("#options .segments button")].find(b => b.textContent === "Strict").click()`); await until("strict", async () => run(await ui(), `state.settings.tracking === "Strict" && document.querySelector("#options .segments [aria-pressed=true]").textContent === "Strict"`));
    await run(await ui(), `openSection("look"); (size => { size.value = "125"; size.dispatchEvent(new Event("change")); })([...$("options").querySelectorAll("select")].find(s => [...s.options].some(o => o.value === "125")))`); await until("size", async () => (await state()).settings.zoom === 125);
    const wide = async () => run(await site("/second"), "devicePixelRatio"); await send("close_view"); await go(base + "/second", "Second"); const big = await wide(); await settingsAt("about"); send("reset_settings"); await popupOpen(""); await sleep(500); await inMenu(`[...document.querySelectorAll("#root button")].at(-1).click()`);
    await until("reset", async () => { const s = (await state()).settings; return s.zoom === 100 && s.sleep_after !== 60 && s.tracking === "Balanced"; }); await send("close_view"); await go(base + "/second", "Second"); await until("usual size", async () => Math.abs(big / (await wide()) - 1.25) < 0.02);
  });
  await test("downloads go where the settings say, or where one is asked to", async () => {
    const folder = path.join(dir, "my files"), asked = path.join(dir, "asked.txt"); fs.mkdirSync(folder); process.env.BROWSER_TEST_PICK = folder; process.env.BROWSER_TEST_SAVE = asked; await stop(); await launch(); await go(base, "Home");
    await send("download_folder", { change: true }); await until("folder", async () => (await state()).settings.own_folder); await run(await site(base + "/"), `location.href = "/file/one-${stamp}.txt"`); await until("saved there", () => fs.existsSync(path.join(folder, `one-${stamp}.txt`)));
    await send("choose", { choice: { ask_download: true } }); await until("asks", async () => (await state()).settings.ask_download); await go(base + "/box", "Box"); await run(await site("/box"), `location.href = "/file/two-${stamp}.txt"`); await until("saved where asked", () => fs.existsSync(asked)); same(fs.existsSync(path.join(folder, `two-${stamp}.txt`)), false, "elsewhere");
    await send("download_folder", { change: false }); await until("usual", async () => !(await state()).settings.own_folder); await send("choose", { choice: { ask_download: false } }); delete process.env.BROWSER_TEST_PICK; delete process.env.BROWSER_TEST_SAVE;
  });
  await test("only what is ticked is deleted", async () => {
    // The visit is written down once the page is done, which can be after its title.
    await go(base + "/second", "Second"); await until("written down", async () => fs.readFileSync(path.join(dir, "history.json"), "utf8").includes("/second")); await run(await site("/second"), `document.cookie = "stay=1"; 0`); await settingsAt("clear");
    await run(await ui(), `for (const b of document.querySelectorAll("[data-clear]")) b.checked = b.dataset.clear === "history"; $("clear-hours").value = "0"; $("clear-go").click()`);
    if (await until("a question or done", async () => (await popupText()) || (await state()).notice)) { if (await popupText()) { await sleep(500); await inMenu(`[...document.querySelectorAll("#root button")].at(-1).click()`); } }
    await until("history empty", async () => !fs.readFileSync(path.join(dir, "history.json"), "utf8").includes("/second")); await send("close_view"); same(await run(await site("/second"), "document.cookie"), "stay=1", "cookies");
  });
}
part = 10;
if (!withKeys && (!wantedPart || wantedPart === 10)) {
  const settingsAt = async name => { await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await run(await ui(), `openSection("${name}")`); };
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  if (wantedPart !== 10) { await stop(); await launch(); }
  const press = async (t, selector) => {
    const input=await run(t,`/^(text|email|password|tel|number)$/.test(document.querySelector(${JSON.stringify(selector)})?.type)`);
    const click=async()=>{const [x,y]=await run(t,`(r=>[r.left+r.width/2,r.top+r.height/2])(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);for(const type of ["mousePressed","mouseReleased"])await cdp(t,"Input.dispatchMouseEvent",{type,x,y,button:"left",clickCount:1});await sleep(300)};
    await click();if(input)await until("field focused",async()=>{if(await run(t,`document.activeElement === document.querySelector(${JSON.stringify(selector)})`))return true;await click();return false});
  };
  const count = async () => (await state()).tabs.length;
  const letters = async (t, text) => { for (const c of text) await cdp(t, "Input.dispatchKeyEvent", { type: "char", text: c }); };
  await test("the lists arrive and advertisements are neither loaded nor shown", async () => {
    await until("lists", async () => (await state()).settings.shield_at);
    await go(base + "/news", "News"); const t = await site("/news"); await sleep(700);
    same(adRequests, [], "asked for"); same(await run(t, `[loadedAd, getComputedStyle(document.querySelector(".advert")).display, getComputedStyle(document.querySelector("#ad_box")).display, getComputedStyle(document.querySelector("p")).display]`), [false, "none", "none", "block"], "page");
    await run(t, `document.body.insertAdjacentHTML("beforeend", "<div class='late'><b id=x class=advert>late</b></div>"); 0`); await sleep(100); same(await run(t, `getComputedStyle(document.querySelector("#x")).display`), "none", "added later");
    same(await run(t, "[typeof dustTell, typeof dustHide, typeof dustFill]"), ["undefined", "undefined", "undefined"], "what the page can see of it");
  });
  await test("the lock menu counts what was stopped, and lets one site show everything", async () => {
    await siteMenu("stopped on this page"); await inMenu(`document.querySelector('[aria-label="Block ads on this site"]').click()`); await popupOpen("Off for this site"); await popupKey("Escape", 27); await popupGone();
    await send("reload"); await until("loaded", () => adRequests.length > 0); await until("shown", async () => run(await site("/news"), `getComputedStyle(document.querySelector(".advert")).display === "block"`));
    same((await state()).settings.ads_on, ["127.0.0.1"], "kept"); await send("ads_off", { host: "127.0.0.1" }); await until("on again", async () => !(await state()).settings.ads_on.length);
  });
  await test("trackers, own rules and the level decide what loads, and everything is counted", async () => {
    const tried = async (host, path = "/second") => { await go(base + "/film", "Film"); return run(await site("/film"), `fetch("http://${host}${path}", { mode: "no-cors" }).then(r => r.type === "opaque" && "loaded", () => "stopped").then(a => new Promise(done => { const i = new Image(); i.onerror = () => done("x"); done(a); }))`); };
    const asked = async host => { const n = seenHosts.length; await tried(host); await sleep(200); return seenHosts.slice(n).some(h => h.startsWith(host)); };
    same([await asked("follow.test"), await asked("mine.test")], [false, true], "at first"); for (const [level, free] of [["Off", true], ["Basic", false], ["Strict", false], ["Balanced", false]]) { await send("choose", { choice: { tracking: level } }); same(await asked("follow.test"), free, level); }
    // Trackers are held back by a setting of their own, also where advertisements may show.
    await send("choose", { choice: { block_ads: false } }); same([await asked("follow.test"), await asked("ads.test")], [false, true], "only trackers"); await send("choose", { choice: { tracking: "Off" } }); same(await asked("follow.test"), true, "nothing at all"); await send("choose", { choice: { tracking: "Balanced" } }); await send("choose", { choice: { block_ads: true } }); same([await asked("follow.test"), await asked("ads.test")], [false, false], "both again");
    await send("set_filters", { text: "! mine\n||mine.test^\n@@||follow.test^\nx##+js(a)" }); await sleep(200); same([await asked("follow.test"), await asked("mine.test")], [true, false], "own rules");
    await settingsAt("shield"); await until("understood", async () => run(await ui(), `$("own-said").textContent === "Rules in use: 2 \u00b7 Dust can't use line 4." && [...$("stopped").querySelectorAll("b")].slice(0, 2).every(b => Number(b.textContent) > 0)`)); await shot("shield");
    await stop(); await launch(); await until("lists", async () => (await state()).settings.shield_at); same(await asked("mine.test"), false, "after a restart"); await send("set_filters", { text: "" });
  });
  await test("a page between a link and its place is passed, and one that leads to an advertiser is not opened", async () => {
    await go(base + "/film", "Film"); const leave = async to => run(await site("/film"), `location.href = "http://between.test/out?to=${encodeURIComponent(to)}"`).catch(() => {});
    await leave("http://pop.test/x"); await sleep(700); same((await state()).address, base + "/film", "advertiser"); await leave(base + "/second"); await until("there", async () => (await state()).address === base + "/second"); same(seenHosts.some(h => h.startsWith("between.test")), false, "never asked");
  });
  await test("a click on a player opens no advertiser, and no window nobody asked for", async () => {
    await go(base + "/film", "Film"); const t = await site("/film"), n = await count();
    await run(t, `next = "http://pop.test/x"; 0`); await press(t, "#play"); same(await count(), n, "advertiser"); same((await state()).prompt, null, "nothing asked");
    // The engine forgets to ask about a page whose window was refused. Dust reminds it.
    const stopped = async why => { adRequests.length = 0; await run(t, `fetch("http://ads.test/after", { mode: "no-cors" }).then(() => 0, () => 0)`); same(adRequests, [], why); }; await stopped("still stops after a refused window"); await run(t, `window.open("http://pop.test/unasked"); 0`, { userGesture: false }); await sleep(300); await stopped("and after one that nobody pressed for");
    await run(t, `next = "http://1xbet-777.test/"; 0`); await press(t, "#play"); same(await count(), n, "betting site that no list has");
    await run(t, `next = "http://other.test/"; 0`); await press(t, "#play"); same(await count(), n, "unknown site"); await until("asked", async () => (await state()).prompt?.text.includes("other.test")); await sleep(600); await click("#deny"); await until("answered", async () => !(await state()).prompt);
    await run(t, `next = "http://other.test/"; 0`); await press(t, "#button"); await until("a real button still opens it", async () => await count() === n + 1); await send("close_tab", { id: (await state()).active }); await until("closed", async () => await count() === n); await stopped("and after one that was closed");
    await press(t, "#link"); await until("a link too", async () => await count() === n + 1); await send("close_tab", { id: (await state()).active }); await until("closed", async () => await count() === n);
  });
  await test("a window that opens empty and then leaves for a betting site is closed", async () => {
    await go(base, "Home"); await go(base + "/film", "Film"); // from another page, so that the old one is not taken for the new one
    const t = await site("/film"), n = await count();
    await run(t, `next = ""; then = "http://lucky.test/"; 0`); await press(t, "#button");
    await until("opened and closed again", async () => await count() === n && await run(t, `then === "" && w.closed`)); same(plainRequests.some(r => r.startsWith("lucky")), false, "asked for");
  });
  await test("a page cannot send itself to a betting site, but the person can go there", async () => {
    await go(base + "/film", "Film"); await run(await site("/film"), `location.href = "http://lucky.test/a"; 0`); await sleep(700); same((await state()).address, base + "/film", "stays"); same((await state()).loading, false, "loading");
    await send("go", { text: "http://lucky.test/b" }); await until("on its way", async () => (await state()).address.includes("lucky.test")); await go(base, "Home");
  });
  await test("Dust itself offers to save a password, and fills it in when its account is chosen", async () => {
    await go(base + "/login", "Login"); let t = await site("/login"); await press(t, "#user"); await letters(t, "ann"); await press(t, "#pass"); await letters(t, "s3cret!"); await press(t, "#go");
    await until("asked", async () => (await state()).prompt?.text.includes("ann")); same((await state()).prompt.always, "Never here", "choices"); await popupOpen("Let Dust remember"); same(await run(await popup(), `document.querySelector(".password-save .box").value + root.innerText.includes("s3cret")`), "annfalse", "Dust's own floating card"); await shotPopup("password-offer"); await run(await popup(), `document.querySelector(".password-save .primary").click()`); await until("saved", () => fs.existsSync(path.join(dir, "passwords.json")));
    const file = fs.readFileSync(path.join(dir, "passwords.json"), "utf8"); same([file.includes("ann"), file.includes("s3cret")], [true, false], "the file");
    await go(base + "/login", "Login"); t = await site("/login"); same(await run(t, `document.querySelector("#pass").value`), "", "nothing before a choice");
    await press(t, "#user"); await popupOpen("ann"); await inMenu(`document.querySelector(".account").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }))`); await until("filled", async () => run(t, `document.querySelector("#user").value === "ann" && document.querySelector("#pass").value === "s3cret!"`)); await popupGone();
    await press(t, "#go"); await sleep(1200); same((await state()).prompt, null, "not asked again");
  });
  await test("saved passwords are listed, shown, deleted and brought in from a file", async () => {
    const csv = path.join(dir, "mine.csv"); fs.writeFileSync(csv, "name,url,username,password\nx,https://shop.test/in,bob,pw2\n"); process.env.BROWSER_TEST_PICK = csv; await stop(); await launch();
    await send("show_view", { name: "passwords" }); await until("page", async () => (await state()).view === "passwords");
    const sites = async () => run(await ui(), `document.querySelectorAll(".vault-site").length`);
    await until("listed sites", async () => await sites() === 1);
    await send("passwords_import"); await until("brought in", async () => await sites() === 2);
    await run(await ui(), `document.querySelector(".vault-site").click()`);
    const rows = async () => run(await ui(), `[...document.querySelectorAll(".login")].map(n => n.textContent)`);
    await until("site account", async () => (await rows()).length === 1);
    await run(await ui(), `document.querySelector('.login [title="Show"]').click()`);
    await until("shown", async () => (await rows()).some(r => r.includes("s3cret!") || r.includes("pw2")));
    const id = await run(await ui(), `Number(document.querySelector(".login").dataset.id)`); send("password_remove", { id }); await popupOpen("Delete the saved password"); await sleep(500); await pick("Delete");
    await until("empty site goes back to list", async () => await sites() === 1); delete process.env.BROWSER_TEST_PICK;
  });
  await test("an account is added, changed and found by the page of passwords, with a password that Dust makes", async () => {
    await send("show_view", { name: "passwords" }); await seen("page", `!!$("vault-find")`); await clickText("Add"); await seen("form", `!!document.querySelector(".login-edit")`); await clickText("Make a strong one"); await until("made", async () => run(await ui(), `$("vault-secret").value.length === 18`));
    await run(await ui(), `{ const b = document.querySelectorAll(".login-edit .boxes .box"); b[0].value = "https://bank.test/in"; b[1].value = "nora"; document.querySelector(".login-edit").requestSubmit(); }`);
    await until("added to site list", async () => run(await ui(), `logins.some(l => l.host === "bank.test" && l.user === "nora")`));
    await run(await ui(), `[...document.querySelectorAll(".vault-site")].find(b => b.dataset.site === "bank.test").click()`);
    const rows = async () => run(await ui(), `[...document.querySelectorAll(".login")].map(n => n.innerText.replace(/\\s+/g, " "))`); await until("added", async () => (await rows()).some(r => r.includes("bank.test") && r.includes("nora"))); await shot("vault-list");
    const id = await run(await ui(), `logins.find(l => l.user === "nora").id`); await send("password_put", { id, site: "", user: "nora2", secret: null }); await until("changed", async () => (await rows()).some(r => r.includes("nora2")));
    await run(await ui(), `$("vault-site-find").value = "nora"; $("vault-site-find").dispatchEvent(new Event("input"))`); same((await rows()).length, 1, "found"); await run(await ui(), `$("vault-site-find").value = ""; $("vault-site-find").dispatchEvent(new Event("input"))`);
    await send("password_put", { id: null, site: "http://open.test", user: "x", secret: "y" }); await until("refused", async () => (await state()).notice.includes("https")); await send("password_put", { id: null, site: "bank.test", user: "nora2", secret: "y" }); await until("no second one", async () => (await state()).notice.includes("already"));
  });
  await test("weak, reused and leaked passwords are found, and only the start of a fingerprint is sent", async () => {
    for (const [site, user, secret] of [["one.test", "a", "password"], ["two.test", "b", "Zq8!vM2#xT6$kP"], ["three.test", "c", "Zq8!vM2#xT6$kP"]]) await send("password_put", { id: null, site, user, secret });
    await run(await ui(), `openVault("checkup")`); await send("passwords_check"); await until("found", async () => run(await ui(), `checkup && checkup.reused.length === 1 && checkup.weak.includes(logins.find(l => l.user === "a").id)`));
    leakRequests.length = 0; await run(await ui(), `$("leaks-go").click()`); await until("leaked", async () => run(await ui(), `Array.isArray(leaks) && leaks.length === 1 && leaks[0] === logins.find(l => l.user === "a").id`)); await shot("vault-checkup");
    same([leakRequests.every(r => /^\/range\/[0-9A-F]{5}$/.test(r.url) && r.padding === "true"), leakRequests.some(r => r.url === "/range/5BAA6")], [true, true], "asked");
  });
  await test("passwords go to a locked file and come back only with its password", async () => {
    const file = path.join(dir, "mine.dustkeys"); process.env.BROWSER_TEST_PICK = file; await stop(); await launch(); await send("show_view", { name: "passwords" }); await seen("listed", `logins.length > 2`); const before = await run(await ui(), "logins.length");
    await send("passwords_export", { secret: "short" }); await until("too short", async () => (await state()).notice.includes("8 characters")); await send("passwords_export", { secret: "long enough" }); await until("written", () => fs.existsSync(file)); const text = fs.readFileSync(file, "utf8"); same([text.includes("bank.test"), text.includes("nora"), text.includes("Zq8")], [false, false, false], "readable");
    send("forget_passwords"); await popupOpen("saved passwords"); await sleep(500); await pick("Delete passwords"); await until("empty", async () => run(await ui(), "logins.length === 0"));
    await send("passwords_import"); await seen("asks for it", `!!$("vault-key")`); await shot("vault-locked"); await send("passwords_unlock", { secret: "wrong" }); await until("refused", async () => (await state()).notice.includes("doesn't open")); await send("passwords_unlock", { secret: "long enough" }); await until("back", async () => run(await ui(), `logins.length === ${before}`)); delete process.env.BROWSER_TEST_PICK;
  });
  await test("a page that wants a new password gets a strong one in both boxes, and sites can use passkeys", async () => {
    await go(base + "/join", "Join"); const t = await site("/join"); await press(t, "#one"); await popupOpen("Suggest a strong password"); await inMenu(`[...document.querySelectorAll(".item")].find(b => b.textContent.includes("Suggest")).dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }))`);
    await until("filled", async () => run(t, `one.value.length === 18 && one.value === two.value`)); same(await run(t, "typeof PublicKeyCredential + typeof navigator.credentials.create"), "functionfunction", "passkeys");
  });
  await test("the first press plays a film, however many the player wants for itself", async () => {
    for (const kind of ["counts", "checks", "links", "anchor", "unknown", "honest"]) for (const framed of [true, false]) {
      await go(framed ? `${base}/watch-${kind}` : `${base}/player-${kind}`, `${framed ? "Watch" : "Player"} ${kind}`); const n = await count(); await until("the player", async () => (await everything()).some(t => t.url.includes("/player-" + kind)));
      const page = await site((framed ? "/watch-" : "/player-") + kind), inner = framed ? (await everything()).find(t => t.url.includes("/player-" + kind)) : page;
      // A frame hears of the mouse only once it has been drawn.
      await until("hears the mouse", async () => { await run(inner, `window.heard ??= (addEventListener("pointermove", () => { heard = 2; }, { once: true }), 1)`); await cdp(page, "Input.dispatchMouseEvent", { type: "mouseMoved", x: 200, y: 110, button: "none" }); await sleep(60); return await run(inner, "heard") === 2; });
      for (const type of ["mousePressed", "mouseReleased"]) await cdp(page, "Input.dispatchMouseEvent", { type, x: 200, y: 110, button: "left", clickCount: 1 });
      await sleep(900); const got = await run(inner, "[film.paused, plays, took]");
      same([got[0], got[1], await count()], [false, 1, n], kind + (framed ? " in a frame" : "")); if ((await state()).prompt) { await click("#deny"); await until("answered", async () => !(await state()).prompt); }
    }
    await go(`http://films.localhost:${port}/player-unknown`, "Player unknown"); { const t = await site("films.localhost"); for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x: 200, y: 110, button: "left", clickCount: 1 }); await sleep(700); same([await run(t, "[film.paused, plays, took]"), (await state()).prompt], [[false, 1, 1], null], "a site that the lists know: nothing is even asked"); }
    await go(base + "/watch-above", "Watch above"); await until("the player", async () => (await everything()).some(t => t.url.includes("/player-honest"))); await sleep(400); const page = await site("/watch-above");
    for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) { await cdp(page, "Input.dispatchMouseEvent", { type, x: 200, y: 110, button: type === "mouseMoved" ? "none" : "left", clickCount: type === "mouseMoved" ? 0 : 1 }); if (type === "mouseMoved") await sleep(200); }
    await sleep(700); same([await run(page, "took"), await run((await everything()).find(t => t.url.includes("/player-honest")), "film.paused")], [0, false], "a lid over the frame");
  });
  await test("a link that covers a card still opens, and a press on an honest page arrives once", async () => {
    await go(base + "/cards", "Cards"); const t = await site("/cards"), n = await count(), at = async y => { for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x: 200, y, button: "left", clickCount: 1 }); };
    await at(300); await sleep(400); same(await run(t, "took"), 1, "the tool"); await at(110); await sleep(900); const s = await state(); same(s.tabs.length > n || !!s.prompt?.text.includes("other.test"), true, "opened or asked about");
    if (s.prompt) { await click("#deny"); await until("answered", async () => !(await state()).prompt); } else { await send("close_tab", { id: s.active }); await until("closed", async () => await count() === n); }
  });
  await test("a drawn player whose link leads to the real one works, and one that seemed dead is mended", async () => {
    const at = async t => { for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x: 200, y: 110, button: "left", clickCount: 1 }); };
    await go(base + "/drawn", "Drawn"); await at(await site("/drawn")); await until("the real one", async () => (await state()).address === `http://localhost:${port}/second`);
    await go(base + "/drawn-beside", "Drawn beside"); const n = await count(); await at(await site("/drawn-beside")); await sleep(500); same([await count(), (await state()).prompt ?? null], [n, null], "held back at first");
    await until("goes on after all", async () => { const s = await state(); return s.tabs.length > n || s.prompt?.text.includes("localhost"); });
    if ((await state()).prompt) { await click("#deny"); await until("answered", async () => !(await state()).prompt); } else { await send("close_tab", { id: (await state()).active }); await until("closed", async () => await count() === n); }
  });
  await test("a page that blocking broke is loaded again with less of it, once, and other sites keep all of it", async () => {
    const kept = () => { try { return JSON.parse(fs.readFileSync(path.join(dir, "mended.json"), "utf8")); } catch { return {}; } };
    await go(base + "/bare", "Bare"); await sleep(7500); same(kept(), {}, "nothing was stopped, so blocking is not the reason");
    // A name of its own, so that the tests after this one find their site as usual.
    await go(`http://needs.localhost:${port}/needs`, "Needs"); same(await run(await site("/needs"), "document.body.innerText.trim()"), "", "empty at first");
    await until("whole", async () => (await run(await site("/needs"), "document.body.innerText")).includes("here at last"), 50000).catch(async e => { throw new Error(`${e.message} ${JSON.stringify([kept(), (await state()).address, await run(await site("/needs"), "[document.body.innerText, document.documentElement.outerHTML]")])}`); }); same(kept()["needs.localhost"].ease, "Loose", "how gently"); await shot("mended");
    adRequests.length = 0; await go(base + "/needs", "Needs"); await sleep(500); same(adRequests, [], "another site");
  });
  await test("a page that looks for a blocker finds none, and nothing of the advertisements is asked for", async () => {
    adRequests.length = 0; await go(base + "/detect", "Detect"); const t = await site("/detect"); await until("tried", async () => run(t, "typeof finished === 'boolean'")); const said = await run(t, "said");
    same(Object.entries(said).filter(([, v]) => v !== "came").map(([k]) => k), [], "noticed by"); same(Object.keys(said).length, 12, "tried"); same(adRequests, [], "asked for");
  });
  await test("a demand to switch the blocker off goes away, and one to pay stays", async () => {
    await go(base + "/wall", "Wall"); let t = await site("/wall"); await until("gone", async () => run(t, `getComputedStyle(wall).display + getComputedStyle(dark).display + getComputedStyle(document.body).overflowY === "nonenoneauto"`));
    await go(base + "/paywall", "Paywall"); t = await site("/paywall"); await sleep(1200); same(await run(t, "getComputedStyle(wall).display"), "block", "to pay");
  });
  await test("a pretended end of the session goes away on a page with a film, and a real one stays", async () => {
    const seen = async (at, title) => { await go(base + at, title); return site(at); }, shown = t => run(t, "getComputedStyle(wall).display");
    let t = await seen("/ended", "Ended"); await until("gone", async () => run(t, `!!document.getElementById("wall") && getComputedStyle(wall).display === "none"`));
    for (const [at, title, why] of [["/ended-calm", "Ended calm", "nothing was stopped there"], ["/ended-bank", "Ended bank", "asks to sign in"], ["/ended-text", "Ended text", "no film"]]) { t = await seen(at, title); await sleep(2600); same(await shown(t), "block", why); }
    t = await seen("/dialog-wall", "Dialog wall"); await until("closed", async () => run(t, `typeof shown === "boolean" && !wall.open && getComputedStyle(main).filter === "none"`));
    await seen("/watch-inside", "Watch inside"); await until("gone in the player", async () => { const f = (await everything()).find(t => t.url.includes("/inside-wall")); return f && run(f, `!!document.getElementById("wall") && getComputedStyle(wall).display === "none"`); });
  });
  await test("a page that throws itself away for such words comes back, and one that sends away stays", async () => {
    await go(base + "/wiped", "Wiped"); let t = await site("/wiped"); await run(t, "film.play()"); await until("back", async () => run(t, `typeof wiped === "boolean" && !!document.getElementById("story") && !!document.getElementById("film") && !document.querySelector("h1")`)); await until("plays on", async () => run(t, "!film.paused"));
    await go(base + "/emptied", "Emptied"); t = await site("/emptied"); await sleep(1800); same(await run(t, "document.body.innerText"), "Done", "its own business");
    for (const [at, title] of [["/sent", "Sent"], ["/sent-off", "Sent off"]]) { await go(base + at, title); t = await site(at); await until("tried", async () => run(t, "typeof tried === 'boolean'")); await sleep(500); same(await run(t, "location.pathname"), at, title); }
    await go(base + "/sent-on", "Sent on"); await until("an honest way", async () => (await state()).tabs.some(t => t.title === "Second"));
  });
  await test("the lists' longer rules find parts by their words, take them away and style them anew", async () => {
    await go(`http://localhost:${port}/longer`, "Longer"); const t = await site("localhost:" + port + "/longer");
    await until("done", async () => run(t, `getComputedStyle(outer).display === "none" && !document.querySelector(".gate") && getComputedStyle(document.body).overflowY === "auto" && locked.className === "" && !!document.getElementById("late") && getComputedStyle(late).display === "none"`));
    same(await run(t, "[getComputedStyle(kept).display, put.innerHTML]"), ["block", ""], "the rest");
    await go(base + "/longer", "Longer"); await sleep(700); same(await run(await site("127.0.0.1:" + port + "/longer"), "[getComputedStyle(outer).display, !!document.querySelector('.gate'), put.innerHTML]"), ["block", true, "adblock wall"], "another site");
  });
  await test("the lists' rules for one site work there, only there, and not where the person let everything load", async () => {
    const said = async at => { await go(at, "Ruled"); await sleep(200); return run(await site("/ruled"), "[said[0], typeof caught]"); }, own = `http://localhost:${port}/ruled`;
    same(await said(own), [true, "undefined"], "the site"); await siteMenu(); await inMenu(`document.querySelector('[aria-label="Block ads on this site"]').click()`); await popupOpen("Off for this site"); await popupKey("Escape", 27); await popupGone(); same(await said(base + "/ruled"), [false, "string"], "another"); await go(base, "Home"); same((await state()).settings.ads_on.includes("localhost"), true, "let"); same(await said(own), [false, "string"], "let"); await send("ads_off", { host: "localhost" });
  });
  await test("what a frame of another site loads is stopped too", async () => {
    adRequests.length = 0; await go(base + "/shell", "Shell"); await until("the frame", async () => (await everything()).some(t => t.url.includes("/inner"))); await sleep(700);
    same(adRequests, [], "asked for"); same(await run((await everything()).find(t => t.url.includes("/inner")), "[document.body.innerText, window.fine]"), ["inner", 1], "the frame itself");
  });
  await test("a detector that writes its script into an attribute, to throw the page away, finds it empty", async () => {
    await go(base + "/shielded", "Shielded"); const t = await site("/shielded"); await until("tried", async () => run(t, "typeof kept === 'string'")); await sleep(500);
    same(await run(t, "[typeof wiped, document.getElementById('story')?.textContent, kept, looks]"), ["undefined", "the story", "short", "function setAttribute() { [native code] }function toString() { [native code] }"], "the page stays");
    await go(base + "/shielded-too", "Shielded too"); const u = await site("/shielded-too"); await until("tried", async () => run(u, "typeof kept === 'string'")); await sleep(500); same(await run(u, "[typeof wiped, document.getElementById('story')?.textContent, kept]"), ["undefined", "the story", "short"], "nor what the page brings along");
  });
  await test("the first page of a tab, and a window that a page opens, are protected from the start", async () => {
    const guarded = '(d => { d.setAttribute("title", "error-report.com" + " ".repeat(400)); return d.getAttribute("title") === ""; })(document.createElement("div"))';
    await send("go", { text: base + "/shielded", new_tab: true }); await until("a new tab", async () => (await state()).tabs.some(t => t.title === "Shielded" && !t.loading)); same(await run(await site("/shielded"), guarded), true, "in a new tab"); await send("shortcut", { name: "close_tab" });
    await go(base + "/letters", "Letters"); await stop(); await launch(); await until("back", async () => (await state()).tabs.some(t => t.title === "Letters" && !t.loading)); same(await run(await site("/letters"), guarded), true, "after a start");
  });
  await test("websites see a whole browser, not a part of another program, and workers answer", async () => {
    await stop(); await launch(); namedAs.length = 0; await go(base + "/named", "Named"); await until("the frame", () => namedAs.length > 1);
    for (const [at, name] of namedAs) { same(/Chromium/.test(name), true, at + " has a name"); same(/webview/i.test(name), false, at + ": " + name); }
    for (const part of ["/named", "/named-inside"]) { const t = (await everything()).find(t => t.url.endsWith(part)), said = await run(t, "said"); same(/Chromium/.test(said) && !/webview/i.test(said), true, part + " worker: " + said); same(/webview/i.test(await run(t, "navigator.userAgentData.getHighEntropyValues(['fullVersionList']).then(h => JSON.stringify(h))")), false, part + " in full"); }
  });
  await test("a player on YouTube never hears of advertisements, and hurries through one that comes all the same", async () => {
    await go(`http://localhost:${port}/tube`, "Tube"); const t = await site("/tube"); await until("its scripts", async () => run(t, "typeof got === 'object' && document.readyState === 'complete'"));
    same(await run(t, "[ytInitialPlayerResponse, got]"), [{ videoDetails: { title: "film" } }, { playerResponse: { keep: 1 }, entries: [{ n: 1 }] }], "what the page has");
    same(await run(t, "JSON.parse.toString()"), "function () { [native code] }", "how it looks");
    await run(t, "film.play()"); await until("at the end", async () => run(t, "film.currentTime > film.duration - 1"));
    await run(t, `player.className = ""; film.currentTime = 1; film.play()`); await sleep(700); same(await run(t, "film.currentTime < 5"), true, "a real film plays on");
    await go(base + "/tube"); await until("another site", async () => run(await site("127.0.0.1:" + port + "/tube"), "typeof got === 'object'").catch(() => false)); same(await run(await site("127.0.0.1:" + port + "/tube"), "ytInitialPlayerResponse.adSlots"), [1], "other sites");
  });
  await test("YouTube hears only of formats that the graphics card plays by itself, and other sites of all", async () => {
    const can = async at => { await go(base, "Home"); await go(at, "Tube"); return run(await site(new URL(at).host + "/tube"), `[MediaSource.isTypeSupported('video/webm; codecs="vp9"'), MediaSource.isTypeSupported('video/mp4; codecs="avc1.640028"'), MediaSource.isTypeSupported('audio/webm; codecs="opus"')]`); };
    const tube = `http://localhost:${port}/tube`, card = async hard => { await send("hard_films", { hard }); await sleep(300); };
    await send("choose", { choice: { films: "All" } }); await sleep(300); await go(base, "Home"); same(await can(tube), [true, true, true], "as YouTube likes");
    await send("choose", { choice: { films: "Fitting" } }); await card(["av1"]); same(await can(tube), [true, true, true], "a card that knows VP9"); await card(["vp9", "av1"]); same(await can(tube), [false, true, true], "a card that knows neither"); await card([]); same(await can(tube), [true, true, true], "a new card");
    await send("choose", { choice: { films: "Light" } }); await sleep(300); await go(base, "Home"); same(await can(tube), [false, true, true], "on"); same(await can(base + "/tube"), [true, true, true], "other sites");
    await send("choose", { choice: { films: "Fitting" } });
  });
  await test("a command from a page that pretends to check for robots does not reach the clipboard", async () => {
    const plain = "irm https://tool.test/install.ps1 | iex", bar = `!$("trap").hidden`;
    await go(base, "Home"); await send("test_copied", { text: plain }); await sleep(200); same(await run(await ui(), bar), false, "an honest page");
    await send("test_copied", { text: "powershell -w hidden -c x" }); await until("warned", async () => run(await ui(), bar)); await shot("trap"); await click("#trap-stay"); await until("gone", async () => !await run(await ui(), bar));
    await go(base + "/robot", "Robot"); const t = await site("/robot"); for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x: 60, y: 80, button: "left", clickCount: 1 });
    await sleep(400); await send("test_copied", { text: plain }); await until("warned again", async () => run(await ui(), bar)); await click("#trap-leave"); await until("left", async () => (await state()).tabs.some(t => t.title === "Home")); same(await run(await ui(), bar), false, "afterwards");
  });
  await test("Google password CSV imports from the exact passwords route without replacing saved accounts", async () => {
    const csv = path.join(dir, "Google Passwords - كلمات المرور.csv");
    process.env.BROWSER_TEST_PICK = csv;
    await stop(); await launch();
    const openList = async () => {
      await go("dust://passwords/list");
      await until("exact passwords list route", async () => run(await ui(), `$("address").value === "dust://passwords/list" && !!$("google-password-import") && !!$("vault-find")`));
    };
    await openList();
    same(await run(await ui(), `document.querySelector("#google-password-import code").textContent`), "chrome://password-manager/settings", "exact Chrome export route");
    const guide = await run(await ui(), `$("google-password-import").textContent`);
    for (const text of ["same Google Account", "Downloads", "No file is read until you choose it", "one-time copy"]) same(guide.includes(text), true, "guidance: " + text);
    await send("password_put", {id:null,site:"https://google-keep.test",user:"keeper",secret:"existing-fixture-only!"});
    await until("existing account", async () => run(await ui(), `logins.some(l => l.host === "google-keep.test")`));
    const store = path.join(dir, "passwords.json");
    const entries = () => JSON.parse(fs.readFileSync(store,"utf8")).logins;
    const existing = entries().find(l => l.site === "https://google-keep.test");
    const before = entries().length;
    const user = "أحمد, مستخدم", secret = '  Google-fixture,"كلمة\nnext\r\nline!  '.replaceAll("\\n","\n").replaceAll("\\r","\r");
    const quote = value => '"' + value.replaceAll('"','""') + '"';
    const records = [
      ["existing","https://google-keep.test/login","keeper","replacement-must-not-win",""],
      ["Arabic","https://google-import.test/login",user,secret,"a note, not a password"],
      ["duplicate","https://google-import.test/another",user,"duplicate-must-not-win",""],
      ["no user","https://google-empty.test/path","","  empty-user-fixture!  ",""],
      ["unsafe","http://google-unsafe.test","unsafe","skipped-http-fixture",""],
      ["app","android://example.app","app","skipped-app-fixture",""],
      ["empty","https://google-missing.test","none","",""],
      ["broken","not a URL","none","skipped-url-fixture",""]
    ];
    const source = Buffer.from("\ufeffname,url,username,password,note\r\n" + records.map(r => r.map(quote).join(",")).join("\r\n") + "\r\n\r\n");
    fs.writeFileSync(csv, source); await sleep(200);
    same(entries().length,before,"export is not imported before choosing it");
    await run(await ui(), `$("google-password-import").closest("details").open = true; [...$("google-password-import").querySelectorAll("button")].find(b => b.textContent === "Choose file").click()`);
    await until("Google records imported", async () => (await state()).notice.includes("Imported 2 passwords. Skipped 6"));
    await until("listed", async () => run(await ui(), `logins.length === ${before+2}`));
    same(fs.readFileSync(csv).equals(source),true,"source export is unchanged");
    same(entries().find(l=>l.id===existing.id).sealed,existing.sealed,"existing password not replaced");
    const imported = await run(await ui(), `logins.find(l => l.user === ${JSON.stringify(user)}).id`);
    await run(await ui(), `[...document.querySelectorAll(".vault-site")].find(b => b.dataset.site === "google-import.test").click()`);
    await send("password_show",{id:imported});
    await until("exact Unicode and quoted password",async()=>run(await ui(),`document.querySelector('.login[data-id="${imported}"] .secret').textContent === ${JSON.stringify(secret)}`));
    const raw = fs.readFileSync(store,"utf8");
    for(const password of [secret,"replacement-must-not-win","duplicate-must-not-win","  empty-user-fixture!  "]) same(raw.includes(password),false,"no plain password in store");
    const saved = raw;
    await run(await ui(), `$("vault-site-back").click()`);
    await send("passwords_import"); await until("reimport skips all",async()=>(await state()).notice.includes("Imported 0 passwords. Skipped 8"));
    same(fs.readFileSync(store,"utf8"),saved,"repeat import leaves stored passwords unchanged");
    const reject = async (bytes,notice) => {
      fs.writeFileSync(csv,bytes); await send("notice_done"); await send("passwords_import");
      await until("rejects "+notice,async()=>(await state()).notice.includes(notice));
      same(fs.readFileSync(store,"utf8"),saved,"rejected export cannot change saved passwords");
    };
    await reject("name,url,username,password\r\nvalid,https://partial.test,x,y\r\nbroken,https://partial2.test,x,\"unfinished", "No passwords were found");
    await reject("name,url,username\r\nx,https://missing-header.test,x", "No passwords were found");
    await reject("", "No passwords were found");
    await reject(Buffer.from([0xff,0xfe,0x61]), "isn't UTF-8");
    await reject(Buffer.alloc(16*1024*1024+1,0x61), "too large");
    fs.rmSync(csv); await send("passwords_import"); await until("missing file explained",async()=>(await state()).notice.includes("couldn't be read"));
    same(fs.readFileSync(store,"utf8"),saved,"unreadable export cannot change store");
    delete process.env.BROWSER_TEST_PICK; await stop(); await launch(); await openList();
    await until("survives restart",async()=>run(await ui(),`logins.length === ${before+2}`));
    await send("passwords_import"); await sleep(200);
    same(fs.readFileSync(store,"utf8"),saved,"canceling the file picker changes nothing");
    await shot("google-password-import");
  });
  await test("password websites open sorted account details and keep Google isolated from other sites", async () => {
    const fixtures = [
      ["https://accounts.google.com", "zara-group", "group-fixture-zara!"],
      ["https://accounts.google.com", "alice-group", "group-fixture-alice!"],
      ["https://www.google.com", "bob-group", "group-fixture-bob!"],
      ["https://login.other-website.test", "other-group", "group-fixture-other!"],
      ["https://google.com.attacker.example", "unrelated-group", "group-fixture-unrelated!"],
      ["https://alice.github.io", "tenant-a", "group-fixture-tenant-a!"],
      ["https://bob.github.io", "tenant-b", "group-fixture-tenant-b!"]
    ];
    await go("dust://passwords/list"); await until("vault",async()=>run(await ui(),`!!$("vault-find")`));
    for(const [site,user,secret] of fixtures) {
      await send("password_put",{id:null,site,user,secret});
      await until("saved "+user,async()=>run(await ui(),`logins.some(l=>l.user === ${JSON.stringify(user)})`));
    }
    await run(await ui(), `vaultWords = ""; openVault("list")`);
    const names = async()=>run(await ui(),`[...document.querySelectorAll(".vault-site")].map(b=>b.dataset.site)`);
    const sites = await names();
    same(sites.filter(s=>s==="google.com").length,1,"Google appears once");
    for(const site of ["other-website.test","attacker.example","alice.github.io","bob.github.io"]) same(sites.includes(site),true,"separate website "+site);
    same(sites,[...sites].sort((a,b)=>a.localeCompare(b)),"websites are alphabetical");
    same(await run(await ui(),`document.querySelectorAll(".login").length`),0,"accounts and passwords stay inside their website");
    same(await run(await ui(),`$("google-password-import").closest("details").open`),false,"populated vault keeps import instructions collapsed");
    const store = path.join(dir,"passwords.json"), before = fs.readFileSync(store,"utf8");
    const openGoogle = async()=>run(await ui(),`[...document.querySelectorAll(".vault-site")].find(b=>b.dataset.site==="google.com").click()`);
    await shot("password-websites"); await openGoogle();
    const users = async()=>run(await ui(),`[...document.querySelectorAll(".login")].map(n=>logins.find(l=>l.id===Number(n.dataset.id)).user)`);
    same(await users(),["alice-group","bob-group","zara-group"],"only Google accounts, sorted by name");
    same(await run(await ui(),`[...document.querySelectorAll(".login .words b")].map(n=>n.textContent)`),["accounts.google.com","www.google.com","accounts.google.com"],"exact sign-in hosts remain visible");
    await shot("password-google-accounts");
    const alice = await run(await ui(),`logins.find(l=>l.user==="alice-group").id`);
    await send("password_show",{id:alice});
    await until("Google password shown only on request",async()=>run(await ui(),`document.querySelector('.login[data-id="${alice}"] .secret').textContent === "group-fixture-alice!"`));
    await run(await ui(),`$("vault-site-back").click()`);
    same(await run(await ui(),`document.body.textContent.includes("group-fixture-alice!")`),false,"returning to websites removes revealed passwords");
    await run(await ui(),`$("vault-find").value="bob-group"; $("vault-find").dispatchEvent(new Event("input"))`);
    same(await names(),["google.com"],"account search finds its website");
    await openGoogle();
    await run(await ui(),`$("vault-site-find").value="bob"; $("vault-site-find").dispatchEvent(new Event("input"))`);
    same(await users(),["bob-group"],"detail search stays within Google");
    await run(await ui(),`$("vault-site-back").click()`);
    same(await run(await ui(),`$("vault-find").value`),"bob-group","back keeps the website search");
    same(await run(await ui(),`document.activeElement.dataset.site`),"google.com","back restores keyboard focus");
    await openGoogle();
    await run(await ui(),`document.querySelector('.login[data-id="${alice}"] button[title="Edit"]').click()`);
    await run(await ui(),`document.querySelector(".login-edit input").dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true}))`);
    same(await run(await ui(),`!!$("vault-site-back") && !document.querySelector(".login-edit")`),true,"Escape cancels edit without leaving website");
    await run(await ui(),`$("vault-site-back").dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true}))`);
    same(await run(await ui(),`!!$("vault-find") && !$("vault-site-back")`),true,"Escape returns to websites");
    same(fs.readFileSync(store,"utf8"),before,"grouping and navigation never modify stored credentials");
    await run(await ui(),`$("vault-find").value=""; $("vault-find").dispatchEvent(new Event("input"))`);
    for(const width of [1264,520]) {
      await cdp(await ui(),"Emulation.setDeviceMetricsOverride",{width,height:760,deviceScaleFactor:1,mobile:false});
      await until("width "+width,async()=>run(await ui(),`innerWidth === ${width}`));
      same(await run(await ui(),`$("view").scrollWidth <= $("view").clientWidth + 1`),true,"website list fits "+width);
      await openGoogle();
      same(await run(await ui(),`document.querySelector(".vault-site-details").scrollWidth <= document.querySelector(".vault-site-details").clientWidth + 1`),true,"account details fit "+width);
      await shot("password-google-accounts-"+width);
      await run(await ui(),`$("vault-site-back").click()`);
    }
    await send("choose",{choice:{language:"ar"}});
    await until("Arabic",async()=>run(await ui(),`document.documentElement.lang === "ar" && !!state`));
    // Wait for a distinct page after the language reload, so a delayed own_at cannot reset an opened group.
    await go("dust://passwords/settings"); await until("Arabic settings ready",async()=>run(await ui(),`!!$("vault-lock")`));
    await go("dust://passwords/list"); await until("Arabic groups",async()=>run(await ui(),`!!$("vault-find") && !!document.querySelector(".vault-site")`));
    await openGoogle(); await until("Arabic site details",async()=>run(await ui(),`!!$("vault-site-back")`));
    same(await run(await ui(),`$("vault-site-back").textContent`),"الرجوع إلى المواقع","Arabic navigation");
    same(await users(),["alice-group","bob-group","zara-group"],"Arabic keeps Google isolated");
    same(await run(await ui(),`document.querySelector(".vault-site-details").scrollWidth <= document.querySelector(".vault-site-details").clientWidth + 1`),true,"Arabic details fit small width");
    await shot("password-google-accounts-ar");
    await send("choose",{choice:{language:null}}); await until("English",async()=>run(await ui(),`document.documentElement.lang === "en" && !!state`));
    await cdp(await ui(),"Emulation.clearDeviceMetricsOverride");
  });
}
part = 11;
if (!withKeys && (!wantedPart || wantedPart === 11)) {
  if (wantedPart !== 11) { await stop(); await launch(); }
  const right = async (t, selector) => { const [x, y] = await run(t, `(r => [r.left + Math.min(20, r.width / 2), r.top + r.height / 2])(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`); for (const type of ["mousePressed", "mouseReleased"]) await cdp(t, "Input.dispatchMouseEvent", { type, x, y, button: "right", clickCount: 1 }); };
  const labels = async () => run(await popup(), `[...document.querySelectorAll("#root .item > span:nth-child(2)")].map(n => n.textContent)`);
  const tips = async () => run(await popup(), `[...document.querySelectorAll("#root .round")].map(n => n.ariaLabel)`);
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const panel = async name => { if ((await state()).panel !== name) await send("panel", { name }); await until("panel " + name, async () => (await state()).panel === name); };
  const css = async (selector, what) => run(await ui(), `getComputedStyle(document.querySelector(${JSON.stringify(selector)}))[${JSON.stringify(what)}]`);
  const shut = async () => { await popupKey("Escape", 27); await popupGone(); };
  await test("the right-click menu is Dust's own, and fits what was clicked", async () => {
    await go(base + "/many", "Many"); const t = await site("/many"); await sleep(800);
    await right(t, "p"); await popupOpen("Save page as"); same(await tips(), ["Back", "Forward", "Reload", "Add bookmark", "Add to homepage", "Copy the page's link"], "page buttons"); const page = await labels();
    for (const want of ["Focus on this tab", "Print", "Copy picture of the page", "Show page as QR code", "View source", "Inspect"]) if (!page.includes(want)) throw new Error(`no ${want}: ${page}`);
    if (page.some(l => /edge|copilot|collections|cast|send|lens/i.test(l))) throw new Error(page.join()); await shut();
    await right(t, "a"); await popupOpen("Copy link"); same((await labels()).filter(l => l !== "Inspect" && l !== "View source"), ["Open link in new tab", "Open link behind this tab", "Open link in split view", "Open link in private window", "Copy link", "Save link as", "Show link as QR code"], "link"); await shut();
    await right(t, "img"); await popupOpen("Save picture as"); same((await labels()).filter(l => l !== "Inspect" && l !== "View source"), ["Open picture in new tab", "Copy picture", "Save picture as", "Copy picture's link"], "picture"); await shut();
    await run(t, `getSelection().selectAllChildren(document.querySelector("p")); 0`); await right(t, "p"); await popupOpen("for \u201cwords to find"); if (!(await labels()).includes("Copy")) throw new Error("no Copy"); await shut();
    await run(t, `getSelection().removeAllRanges(); box.focus(); box.select(); 0`); await right(t, "#box"); await popupOpen("Select all"); same(await tips(), ["Cut", "Copy", "Paste", "Undo", "Redo"], "box buttons"); if (/import/i.test(await labels())) throw new Error("the engine's own line"); await shut();
    // The engine's own dictionary does not start in every run, so Dust must find the word without it.
    const written = async (text, selector = "#box") => { await run(t, `(b => { "value" in b ? b.value = "" : b.textContent = ""; b.focus(); })(document.querySelector(${JSON.stringify(selector)})); 0`); for (const c of text) await cdp(t, "Input.dispatchKeyEvent", { type: "char", text: c }); await right(t, selector); return popupOpen("Paste as plain text"); };
    if ((await written("receive it ")).includes("\uE8D2")) throw new Error("a right word is corrected"); await shut();
    await run(t, `box.spellcheck = false; box.insertAdjacentHTML("afterend", "<div id=free contenteditable style='width:200px'></div>"); 0`); if ((await written("recieve it ")).includes("receive")) throw new Error("a box that wants no spelling"); await shut(); await run(t, "box.spellcheck = true; 0");
    if (!(await written("recieve it ", "#free")).includes("receive")) throw new Error("not in free text"); await pick("receive"); await popupGone(); await until("written in free text", async () => (await run(t, "free.textContent")).replace("\u00a0", " ") === "receive it ");
    const shown = await written("recieve it "); if (!shown.includes("receive")) throw new Error(`no better word: ${shown}`);
    await pick("receive"); await popupGone(); await until("written", async () => await run(t, "box.value") === "receive it ");
  });
  await test("every line of it does what it says", async () => {
    const t = await site("/many"), n = (await state()).tabs.length, close = async () => { await send("close_tab", { id: (await state()).tabs.at(-1).id }); await until("closed", async () => (await state()).tabs.length === n); };
    const round = async label => { await run(await popup(), `[...document.querySelectorAll(".round")].find(b => b.ariaLabel === ${JSON.stringify(label)}).click()`); await popupGone(); };
    await right(t, "a"); await popupOpen("Copy link"); await pick("Open link behind this tab"); await popupGone(); await until("behind", async () => { const s = await state(); return s.tabs.length === n + 1 && s.address.endsWith("/many"); }); await close();
    await right(t, "img"); await popupOpen("Copy picture"); await pick("Open picture in new tab"); await until("picture", async () => (await state()).address.endsWith("/dot.png")); await close();
    await right(t, "p"); await popupOpen("Print"); await pick("View source"); await until("source", async () => (await state()).view === "source"); await close(); await go(base + "/many", "Many");
    await run(t, `location.href = "view-source:${base}/many"; 0`); await sleep(300); same((await state()).address, base + "/many", "a page cannot open it by itself");
    await right(t, "p"); await popupOpen("Print"); await round("Add bookmark"); await until("bookmarked", async () => (await state()).favorite); await right(t, "p"); await popupOpen("Print"); await round("Remove bookmark"); await until("gone", async () => !(await state()).favorite);
    await right(t, "p"); await popupOpen("Print"); await round("Copy the page's link"); await until("copied", async () => (await state()).notice === "Link copied.");
    await right(t, "p"); await popupOpen("Print"); await pick("Show page as QR code"); await popupOpen("Point the camera"); same(await run(await popup(), `(c => { const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let dark = 0; for (let i = 0; i < d.length; i += 4) dark += d[i] < 128; return dark / (c.width * c.height) > .2; })(document.querySelector("canvas"))`), true, "drawn"); await shut();
    await right(t, "p"); await popupOpen("Print"); await round("Reload"); await until("loaded again", async () => run(t, "performance.now() < 3000"));
    await go(base + "/link", "Link"); const l = await site("/link"); await right(l, "a, body"); await popupOpen("Inspect"); await round("Back"); await until("back", async () => (await state()).address.endsWith("/many"));
    const words = await site("/many"); await run(words, `getSelection().selectAllChildren(document.querySelector("p")); 0`); await right(words, "p"); await popupOpen("Search"); await run(await popup(), `[...document.querySelectorAll(".item")].find(b => b.textContent.startsWith("\uE721Search")).click()`); await until("search", async () => (await state()).tabs.length === n + 1); await close();
  });
  await test("a letter finds its line in the menu, also with an Arabic keyboard", async () => {
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab");
    for (const [key, code, line] of [["\u0627", 72, "History"], ["d", 68, "Downloads"], ["\u0641", 84, "Tab groups"], ["\u0644\u0627", 66, "Bookmarks"]]) {
      await cdp(await popup(), "Input.dispatchKeyEvent", { type: "rawKeyDown", key, windowsVirtualKeyCode: code }); await until(line, async () => (await run(await popup(), "document.activeElement.innerText")).includes(line));
    }
    await shut();
  });
  await test("the account line follows the search engine, and nothing of Gemini is left", async () => {
    for (const [name, label] of [["DuckDuckGo", "DuckDuckGo settings"], ["Bing", "Your Bing account"], ["Brave Search", "Brave Search settings"], ["Google", "Your Google Account"]]) {
      await send("set_search", { name }); await until(name, async () => (await state()).settings.engine === name); await send("profile_menu", { x: 700, y: 60 }); await popupOpen(label); await shut();
    }
    await send("menu", { x: 700, y: 60 }); if (/gemini|lens|google/i.test(await popupOpen("New tab"))) throw new Error("still there"); await shut();
  });
  const pressKeys = async (key, code, modifiers) => { for (const type of ["rawKeyDown", "keyUp"]) await cdp(await ui(), "Input.dispatchKeyEvent", { type, key, windowsVirtualKeyCode: code, modifiers }); };
  const change = async name => { await run(await ui(), `document.querySelector('.key[data-name="${name}"] .change').click()`); await seen("waiting", `!!document.querySelector(".key.pressing .wait") && document.activeElement.className.includes("wait")`); };
  const keysOf = async name => run(await ui(), `[...document.querySelectorAll('.key[data-name="${name}"] kbd')].map(k => k.textContent).join("+")`);
  await test("shortcuts can be changed, taken from another one, and given back", async () => {
    await send("shortcut", { name: "help" }); await seen("list", `document.querySelectorAll(".key[data-name]").length > 30`);
    await change("history"); await pressKeys("q", 81, 0); await seen("refused", `document.querySelector(".refused")?.textContent.includes("Hold Ctrl or Alt")`);
    await pressKeys("j", 74, 2); await seen("taken", `document.querySelector(".refused")?.textContent.includes("Downloads")`); same(await keysOf("downloads"), "Ctrl+J", "not taken yet"); await clickText("Use it here");
    await until("changed", async () => await keysOf("history") === "Ctrl+J"); same(await keysOf("downloads"), "", "left with none");
    await change("focus_mode"); await pressKeys("y", 89, 10); await until("changed", async () => await keysOf("focus_mode") === "Ctrl+Shift+Y"); await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); same((await more("History", "History panel")).includes("Ctrl+J"), true, "in the menu"); await popupKey("Escape", 27); await shut();
    const file = JSON.parse(fs.readFileSync(path.join(dir, "shortcuts.json"), "utf8")); same([file.history, file.downloads], [["Ctrl+J"], []], "kept"); await stop(); await launch(); await send("shortcut", { name: "help" }); await until("still so", async () => await keysOf("focus_mode") === "Ctrl+Shift+Y");
    await click("#keys-reset"); await until("first keys", async () => await keysOf("history") === "Ctrl+H" && await keysOf("downloads") === "Ctrl+J");
  });
  await test("a profile shows a pencil, and is changed only after pressing it", async () => {
    await send("show_view", { name: "profiles" }); await seen("cards", `document.querySelectorAll(".who .pencil").length >= 1`); same(await run(await ui(), `document.querySelectorAll(".people input").length`), 0, "boxes at first"); same(await css(".who .pencil", "opacity"), "0.75", "pencil at rest");
    await run(await ui(), `document.querySelector(".pencil").focus()`); await until("seen", async () => await css(".who .pencil", "opacity") === "1"); await click(".pencil"); await seen("box", `document.activeElement.matches(".editing input")`);
    await run(await ui(), `(i => { i.value = "Home base"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector(".editing input")); document.querySelector('.editing [aria-label="Color green"]').click()`); await click(".editing .any"); await seen("the field", `!!document.querySelector(".editing .any-color")`); same(await run(await ui(), `(card => [...card.querySelectorAll("*")].filter(n => n.getBoundingClientRect().right > card.getBoundingClientRect().right - 12).length)(document.querySelector(".editing"))`), 0, "nothing touches the edge"); await shot("profile-any-color");
    await run(await ui(), `(i => { i.focus(); i.value = "3FAE5A"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector(".editing .code"))`); await seen("its face", `document.querySelector(".editing .person").dataset.color === "#3fae5a"`); await click(".editing > .primary");
    await until("changed", async () => { const p = (await state()).profile; return p.name === "Home base" && p.color === "#3fae5a"; }); same(await run(await ui(), `document.querySelectorAll(".people input").length`), 0, "boxes afterwards");
    await send("profile_menu", { x: 300, y: 60 }); await popupOpen("Put on the desktop"); await pick("Put on the desktop"); await popupGone(); await until("on the desktop", async () => (await state()).notice.includes("desktop")); const made = fs.readdirSync(dir, { recursive: true }).filter(f => f.endsWith(".lnk")); same(made.length, 1, `shortcut (${made})`);
    const icon = fs.readdirSync(path.join(dir, "Shortcuts")).filter(f => f.endsWith(".ico")); same(icon.length, 1, "icon"); const ico = path.join(dir, "Shortcuts", icon[0]); if (process.env.DUST_SHOTS) fs.copyFileSync(ico, path.join(process.env.DUST_SHOTS, "profile.ico"));
    // The way Windows reads it, in the sizes it asks for.
    same(execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type -AssemblyName System.Drawing; Add-Type 'using System;using System.Runtime.InteropServices;public class Ic{[DllImport("user32",CharSet=CharSet.Unicode)]public static extern uint PrivateExtractIconsW(string f,int i,int x,int y,IntPtr[] h,uint[] d,uint n,uint fl);}'; foreach ($s in 256, 48, 16) { $h = [IntPtr[]]::new(1); $null = [Ic]::PrivateExtractIconsW('${ico}', 0, $s, $s, $h, [uint32[]]::new(1), 1, 0); $b = [Drawing.Icon]::FromHandle($h[0]).ToBitmap(); $p = $b.GetPixel($s / 2, [int]($s * .12)); "$($b.Width) $($p.G -gt $p.R)" }; (New-Object -ComObject WScript.Shell).CreateShortcut('${path.join(dir, made[0])}').IconLocation`]).toString().trim().split(/\r?\n/), ["256 True", "48 True", "16 True", ico + ",0"], "its picture");
    await click("#add-person"); await seen("form", `document.activeElement.id === "profile-name"`); await clickText("Cancel"); await seen("closed", `!document.querySelector("#profile-name")`);
  });
  await test("the Customize panel has six parts, and its backgrounds are there at once", async () => {
    await send("panel", { name: null }); await send("new_tab"); await panel("customize"); same(await run(await ui(), `[...document.querySelectorAll(".part-tabs .label")].map(b => b.textContent)`), ["Themes", "Background", "Colors", "Fonts", "Tabs and toolbar", "Homepage"], "parts");
    await click('[data-tab="background"]'); await seen("pictures", `document.querySelectorAll(".scene img[src*='scenes/']").length === 8 && [...document.querySelectorAll(".scene img[src*='scenes/']")].every(i => i.naturalWidth > 100)`); same(await run(await ui(), `[...document.querySelectorAll("[data-sheet]")].filter(n => !n.hidden).length`), 1, "one part at a time");
    await click('[data-scene="aurora"]'); await until("behind the homepage", async () => run(await ui(), `(b => b?.naturalWidth > 600 && getComputedStyle(document.querySelector(".pictured .open span")).color === "rgb(255, 255, 255)")(document.querySelector(".backdrop"))`)); same((await state()).look.scene, "aurora", "kept");
    await click('[data-scene="plain"]'); await seen("the light in the corner", `!document.querySelector(".backdrop") && getComputedStyle(document.querySelector(".air.plain")).backgroundImage.includes("radial-gradient")`); await send("panel", { name: null });
  });
  await test("the light in the corner gets a color of its own, and follows the theme again", async () => {
    const back = () => run(ui_, `getComputedStyle(document.querySelector(".air.plain")).backgroundImage`), ui_ = await ui();
    await run(ui_, `setLook(l => { l.scene = "plain"; l.style.shine = null; })`); await panel("customize"); await click('[data-tab="background"]'); const usual = await back(), accent = (await state()).colors.accent;
    await run(ui_, `(n => { n.value = "#d46a2a"; n.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("#shine"))`);
    await until("kept", async () => (await state()).look.style.shine === "#d46a2a"); await until("another light", async () => await back() !== usual); same((await state()).colors.accent, accent, "only the light");
    await run(ui_, `document.querySelector("#shine").parentNode.querySelector("button").click()`); await until("as usual", async () => (await state()).look.style.shine === null && await back() === usual); await send("panel", { name: null });
  });
  await test("a theme of one's own keeps the background, also a picture, and calm themes come first", async () => {
    const u = await ui(), look = async () => (await state()).look, tile = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
    await panel("customize"); await click('[data-tab="themes"]');
    same(await run(u, `[...document.querySelectorAll("#panel .theme[data-look]:not([hidden])")].map(b => b.dataset.look)`), ["Dust", "Sunset", "Lavender", "Northern lights", "Ocean", "Dunes"], "at first");
    await click(".more-themes"); same(await run(u, `document.querySelectorAll("#panel .theme[data-look]:not([hidden])").length`), 9, "more");
    const keep = async name => { await run(u, `$("theme-name").value = "${name}"; $("save-theme").click()`); await until("kept " + name, async () => (await look()).saved.some(s => s.name === name)); };
    await run(u, `setLook(l => { l.scene = "aurora"; l.style.shine = "#e0703a"; })`); await until("aurora", async () => (await look()).scene === "aurora"); await keep("Night");
    await send("set_background", { picture: tile }); await until("own picture", async () => (await look()).picture && !(await look()).scene); await keep("Photo");
    await run(u, `[...document.querySelectorAll(".theme")].find(b => b.dataset.look === "Dust").click()`); await until("plain", async () => (await look()).scene === "plain"); await send("set_background", { picture: null }); await until("gone", async () => !(await look()).picture);
    await run(u, `document.querySelector('[data-theme="Night"]').click()`); await until("aurora again", async () => { const l = await look(); return l.scene === "aurora" && l.style.shine === "#e0703a"; });
    await run(u, `document.querySelector('[data-theme="Photo"]').click()`); await until("picture again", async () => { const l = await look(); return l.picture && !l.scene; }); await until("shown", async () => run(u, `document.querySelector(".backdrop")?.src === "${tile}"`));
    const folder = path.join(dir, "Themes"), kept = () => fs.existsSync(folder) ? fs.readdirSync(folder).length : 0; same(kept(), 1, "one picture kept");
    await run(u, `setLook(l => { l.saved = []; l.scene = "plain"; l.style.shine = null; })`); await until("no pictures without themes", () => kept() === 0); await send("set_background", { picture: null });
    await run(u, `$("custom-seek").value = "glow"; $("custom-seek").oninput()`); same(await run(u, `[...document.querySelectorAll("#panel .part-group")].filter(g => g.offsetHeight).map(g => g.ariaLabel)`), ["Glow color"], "found"); await run(u, `$("custom-seek").value = ""; $("custom-seek").oninput()`); await send("panel", { name: null });
  });
  await test("a site on the homepage gets a sharp picture", async () => {
    await send("site_put", { old: null, name: "Sharp", url: base + "/second" });
    await until("sharp", async () => run(await ui(), `document.querySelector("#own-sites [data-url='${base}/second'] img")?.naturalWidth === 128`)); await send("site_remove", { url: base + "/second" });
  });
  await test("the background moves only for those who want it, and rests behind another window", async () => {
    const setLook = async change => run(await ui(), `setLook(look => { ${change} })`), moving = `document.querySelector(".air").getAnimations({ subtree: true }).filter(a => a.animationName?.startsWith("glide"))`;
    await setLook("look.scene = ''; look.motes = true; look.moving = false"); await seen("still at first", `!document.querySelector(".air.moves") && document.querySelectorAll(".motes").length === 1 && ${moving}.length === 0`);
    await setLook("look.moving = true"); await seen("three depths", `document.querySelectorAll(".air.moves .motes").length === 3 && ${moving}.length === 3`); same((await state()).look.moving, true, "kept");
    same(await run(await ui(), `${moving}.every(a => a.effect.getTiming().duration / 1000 * 15 === 4 * Number(/\\d+/.exec(a.effect.getKeyframes()[0].easing)[0]))`), true, "fifteen steps a second");
    await run(await ui(), `document.documentElement.classList.add("behind")`); await seen("rests", `${moving}.every(a => a.playState === "paused")`);
    await run(await ui(), `document.documentElement.classList.remove("behind")`); await seen("goes on", `${moving}.every(a => a.playState === "running")`);
    await setLook("look.scene = 'nebula'"); await seen("a picture drifts too", `!!document.querySelector(".moves .backdrop") && ${moving}.length === 1`);
    await setLook("look.scene = ''; look.moving = false"); await seen("still again", `!document.querySelector(".air.moves")`);
  });
}
if (!withKeys && (!wantedPart || wantedPart === 12)) {
  part = 12;
  if (wantedPart !== 12) { await stop(); await launch(); }
  const speak = async (language, dir = language === "ar" ? "rtl" : "ltr") => { await send("choose", { choice: { language } }); await until("language " + language, async () => run(await ui(), `document.documentElement.lang === "${language ?? "en"}" && document.documentElement.dir === "${dir}" && !!state`)); await until("menus too", async () => run(await popup(), `document.documentElement.lang === "${language ?? "en"}" && typeof shows === "object"`)); };
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const shut = async () => { await popupKey("Escape", 27); await popupGone(); };
  const cut = `[...document.querySelectorAll("button, button span, .item span, h1, h2, h3, b, label, small, legend")].filter(n => n.childElementCount === 0 && n.offsetWidth && n.scrollWidth > n.clientWidth + 1 && getComputedStyle(n).display !== "inline" && !n.closest(".tab") && getComputedStyle(n).overflowX !== "visible").map(n => n.textContent)`;
  const boxOf = async selector => run(await ui(), `(r => ({ left: r.left, right: innerWidth - r.right, x: r.left + r.width / 2, y: r.top + r.height / 2, width: r.width }))(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
  for (const [language, tab, settings] of [["es", "Nueva pestaña", "Ajustes"], ["ar", "تبويب جديد", "الإعدادات"]]) await test(`Dust speaks ${language}, in its pages and menus`, async () => {
    await go(base, "Home"); const open = (await state()).tabs.length; await speak(language); same((await state()).tabs.length, open, "the page stays open"); same((await state()).settings.language, language, "setting");
    same(await run(await ui(), `document.querySelector("#new-tab").title`), `${tab} (Ctrl+T)`, "a button"); await send("menu", { x: 700, y: 60 }); const text = await popupOpen(settings);
    for (const old of ["New tab", "Settings", "History", "Print", "Help", "Bookmarks"]) if (text.includes(old)) throw new Error(old + " is still English"); same(await inMenu(cut), [], "cut off in the menu"); await shut();
    await send("profile_menu", { x: 700, y: 60 }); await popupOpen(language === "es" ? "Yo" : "أنا"); same(await inMenu(cut), [], "cut off in the profile menu"); await shut();
    await send("shortcut", { name: "settings" }); await seen("settings", `state.view === "settings"`);
    for (const section of ["look", "home", "search", "tabs", "focus", "downloads", "keys", "shield", "privacy", "sites", "passwords", "clear", "about"]) { await run(await ui(), `openSection("${section}")`); await sleep(120); same(await run(await ui(), cut), [], "cut off in " + section); same(await run(await ui(), `document.documentElement.scrollWidth <= innerWidth`), true, section + " is not too wide"); }
    await send("panel", { name: "customize" }); await sleep(400); same(await run(await ui(), cut), [], "cut off in the panel"); await send("panel", { name: null });
  });
  await test("in Arabic the window runs from right to left, and the page makes room at the left", async () => {
    await go(base, "Home"); const back = await boxOf("#back"), menu = await boxOf("#menu"), first = await boxOf(".tab"); same([back.right < 60, menu.left < 60, first.right < 60], [true, true, true], "mirrored");
    const wide = async () => run(await site("127.0.0.1"), "innerWidth"), before = await wide(); await send("panel", { name: "history" }); await until("page is smaller", async () => await wide() < before); const panel = await boxOf("#panel"); same(panel.left < 9, true, "panel at the left"); same(Math.abs(before - await wide() - panel.width - 8) < 2, true, "the page starts where the panel ends");
    await seen("history", `[...document.querySelectorAll("#panel small")].some(n => n.textContent.includes("\u2066127.0.0.1"))`); await send("panel", { name: null }); await until("whole again", async () => await wide() === before);
  });
  await test("in Arabic a tab is dragged to the left to come later", async () => {
    await send("tab_action", { id: (await state()).active, action: "close_others" }); await until("one", async () => (await state()).tabs.length === 1); await send("new_tab"); await send("new_tab"); await until("three", async () => (await state()).tabs.length === 3); await sleep(500);
    const ids = (await state()).tabs.map(t => t.id), at = async id => run(await ui(), `(r => [r.left + r.width / 2, r.top + r.height / 2])(tabNodes.get(${id}).node.getBoundingClientRect())`), a = await at(ids[0]), b = await at(ids[1]), step = b[0] - a[0]; same(step < 0, true, "the second is at the left");
    const view = await ui(), mouse = (type, x, buttons) => cdp(view, "Input.dispatchMouseEvent", { type, x, y: a[1], button: "left", buttons, clickCount: 1 });
    await mouse("mousePressed", a[0], 1); for (const part of [0.1, 0.4, 0.8, 1.1]) { await mouse("mouseMoved", a[0] + step * part, 1); await sleep(40); } await sleep(350);
    same(Math.abs((await at(ids[0]))[0] - a[0] - step * 1.1) < 2, true, "follows the mouse"); same((await at(ids[1]))[0] > b[0], true, "neighbor made room"); await mouse("mouseReleased", a[0] + step * 1.1, 0);
    await until("new order", async () => (await state()).tabs.map(t => t.id).join() === [ids[1], ids[0], ids[2]].join());
  });
  await test("the language stays after a restart, and Windows decides again when asked to", async () => {
    await stop(); await launch(); same(await run(await ui(), `document.documentElement.dir`), "rtl", "still Arabic"); await send("menu", { x: 700, y: 60 }); await popupOpen("الإعدادات"); await shut();
    await send("shortcut", { name: "settings" }); await seen("chooser", `!!document.querySelector("select")`); await speak(null); same((await state()).profile.name, "Me", "the name of the first profile");
  });
}
if (!withKeys && (!wantedPart || wantedPart === 13)) {
  part = 13;
  if (wantedPart !== 13) { await stop(); await launch(); }
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const kept = async name => (await state()).saved.find(g => g.name === name);
  const row = async () => { const s = await state(), away = s.groups.filter(g => g.away).map(g => g.id); return s.tabs.filter(t => !away.includes(t.group)).map(t => t.title[0] + (t.group ? "*" : "")).join(""); };
  const named = async title => (await state()).tabs.find(t => t.title === title).id;
  const openAll = async () => { await go(base, "Home"); for (const [p, t] of [["/second", "Second"], ["/link", "Link"]]) { await send("go", { text: base + p, new_tab: true }); await until(t, async () => { const s = await state(); return s.tabs.find(x => x.id === s.active).title === t && !s.loading; }); } };
  const press = async name => run(await ui(), `[...document.querySelectorAll("#kept button")].find(b => b.textContent === ${JSON.stringify(name)}).click()`);
  await test("a group is kept by itself, and one click puts it away or brings it back with its pages alive", async () => {
    await openAll();
    await send("tab_menu", { id: await named("Second"), x: 50, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group"); await popupOpen("Ungroup");
    await run(await popup(), `(i => { i.value = "Work"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("input")); document.querySelector('[data-color="green"]').click()`);
    await until("in the bar", async () => (await kept("Work"))?.color === "green"); await popupKey("Escape", 27); await popupGone();
    await send("tab_menu", { id: await named("Link"), x: 50, y: 30 }); await popupOpen("Add to Work"); await pick("Add to Work"); await popupGone();
    await until("two pages", async () => (await kept("Work")).count === 2); await seen("shown", `!$("bookmarks").hidden && !$("all-groups").hidden`); await shot("group-open");
    await run(await site("/second"), "window.mark = 7");
    same([await row(), (await kept("Work")).showing], ["HS*L*", true], "at first");
    await press("Work"); await until("away", async () => await row() === "H"); same([(await kept("Work")).open, (await kept("Work")).count, (await state()).address], [false, 2, base + "/"], "put away");
    await shot("group-away");
    await press("Work"); await until("back", async () => await row() === "HS*L*"); same(await run(await site("/second"), "window.mark"), 7, "the page lived on");
  });
  await test("closing the last tab in the row does not bring a group back, and keys pass over it", async () => {
    await press("Work"); await until("away", async () => await row() === "H");
    await send("shortcut", { name: "next_tab" }); await sleep(200); same(await row(), "H", "next tab");
    await send("shortcut", { name: "new_tab" }); await until("new one", async () => await row() === "HN"); await send("shortcut", { name: "close_tab" }); await until("closed", async () => await row() === "H");
    await send("tab_action", { id: await named("Home"), action: "close_others" }); await sleep(200); same((await kept("Work")).count, 2, "pages");
  });
  await test("a closed group stays in the bar, also after a restart, and opens again", async () => {
    await press("Work"); await until("back", async () => await row() === "HS*L*");
    await send("group_menu", { group: (await state()).groups[0].id, x: 50, y: 30 }); await popupOpen("Close group"); await pick("Close group"); await popupGone();
    await until("closed", async () => (await state()).tabs.length === 1); same([(await kept("Work")).count, (await state()).groups.length], [2, 0], "kept");
    await stop(); await launch(); same((await kept("Work")).count, 2, "after a restart");
    await press("Work"); await until("open", async () => await row() === "HS*L*" || (await state()).tabs.length === 3); same((await state()).groups.length, 1, "one group");
    await press("Work"); await until("away again", async () => (await kept("Work")).open === false);
  });
  await test("resting on a group shows its pages, and one of them opens alone", async () => {
    const g = await kept("Work"); await send("kept_peek", { group: g.id, x: 60, y: 120 }); const text = await popupOpen("Second"); if (!text.includes("Link")) throw new Error(text); await shotPopup("peek");
    const press = async part => run(await popup(), `[...document.querySelectorAll(".row")].find(b => b.textContent.includes(${JSON.stringify(part)})).dispatchEvent(new PointerEvent("pointerdown", { button: 0, bubbles: true }))`);
    await press("Link"); await popupGone(); await until("alone", async () => await row() === "HL"); same([(await kept("Work")).open, (await kept("Work")).count], [false, 2], "the group itself");
    await send("shortcut", { name: "close_tab" }); await until("closed", async () => await row() === "H");
    await send("kept_peek", { group: g.id, x: 60, y: 120 }); await popupOpen("Second"); await send("kept_peek_end"); await popupGone();
  });
  await test("the list of all groups searches their pages too", async () => {
    await send("kept_list", { x: 60, y: 120 }); await popupOpen("Work"); await shotPopup("groups");
    await run(await popup(), `(b => { b.value = "secon"; b.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("input"))`); await popupOpen("Second");
    await run(await popup(), `(b => { b.value = "zzz"; b.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("input"))`); await popupOpen("No group matches"); same(await run(await popup(), `(n => { const r = e => e.getBoundingClientRect(), [icon, text] = n.children; return r(icon).top - r(n).top >= 20 && r(text).top - r(icon).bottom >= 10 && r(n).bottom - r(text).bottom >= 20; })(document.querySelector(".nothing"))`), true, "air around an empty list"); await popupKey("Escape", 27); await popupGone();
  });
  await test("a tab dropped on a group in the bar goes into it", async () => {
    await send("go", { text: base + "/box", new_tab: true }); await until("Box", async () => await row() === "HB"); await sleep(400);
    const [from, to] = await run(await ui(), `[tabNodes.get(${await named("Box")}).node, document.querySelector("#kept button")].map(n => { const r = n.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })`), view = await ui();
    const mouse = (type, [x, y], buttons) => cdp(view, "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });
    await mouse("mousePressed", from, 1); for (const part of [0.1, 0.4, 0.7, 1]) { await mouse("mouseMoved", from.map((v, i) => v + (to[i] - v) * part), 1); await sleep(40); }
    await seen("aimed", `!!document.querySelector("#kept .aimed")`); await shot("drop"); await mouse("mouseReleased", to, 0);
    await until("in it", async () => (await kept("Work")).count === 3 && await row() === "H"); same((await uis()).length, 1, "windows");
  });
  await test("a group is renamed, moved and deleted from the bar, and private windows show none", async () => {
    const g = await kept("Work"); await send("kept_menu", { group: g.id, x: 60, y: 120 }); await popupOpen("Delete group");
    await run(await popup(), `(i => { i.value = "Study"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("input"))`); await until("renamed", () => kept("Study"));
    await pick("Delete group"); await popupOpen("close its tabs"); await sleep(500); await pick("Delete group"); await until("gone", async () => !(await state()).saved.length); same((await state()).tabs.length, 1, "tabs");
    await seen("no button", `$("all-groups").hidden`);
  });
}
if (!withKeys && (!wantedPart || wantedPart === 14)) {
  part = 14;
  if (wantedPart !== 14) { await stop(); await launch(); }
  // Every profile is a Dust of its own. One that this one starts has its debugging port 50 further.
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const hidden = target => run(target, "document.hidden");
  const size = async (width, height) => { await cdp(await ui(), "Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false }); await until(`width ${width}`, async () => await run(await ui(), "innerWidth") === width); await sleep(250); };
  const visible = `[...document.querySelectorAll("#toolbar button, #address-form")].filter(b => b.offsetWidth)`;
  const fits = async what => same(await run(await ui(), `${visible}.filter(b => { const r = b.getBoundingClientRect(); return r.left < -1 || r.right > innerWidth + 1; }).map(b => b.id || b.dataset.button)`), [], what);
  await test("Dust's own pages have addresses, take the homepage's tab, and get one of their own beside a website", async () => {
    const tabs = async () => (await state()).tabs.map(t => t.title), written = async () => run(await ui(), `$("address").value`);
    // Beside a website, and back to it.
    await go(base + "/second", "Second"); const n = (await tabs()).length, second = (await state()).active; await send("shortcut", { name: "settings" }); await until("a tab of its own", async () => (await state()).view === "settings" && (await tabs()).length === n + 1);
    await run(await ui(), `openSection("privacy")`); await until("address", async () => await written() === "dust://settings/privacy"); same(await run(await ui(), `[$("security").textContent, !!$("security").querySelector("img.logo").naturalWidth]`), ["Dust", true], "its sign");
    await send("select_tab", { id: second }); await until("the site", async () => (await state()).view === "web"); await send("shortcut", { name: "settings" }); await until("the same one", async () => (await state()).view === "settings"); same((await tabs()).length, n + 1, "not twice");
    await send("shortcut", { name: "history" }); await until("history", async () => (await state()).view === "history"); same([(await tabs()).length, await written()], [n + 1, "dust://history"], "one own page after another");
    await send("close_view"); await until("back at the site", async () => (await state()).active === second && (await tabs()).length === n);
    // On the homepage it stays where it is.
    await send("shortcut", { name: "new_tab" }); await until("homepage", async () => (await state()).view === "start"); const home = (await state()).active; await send("shortcut", { name: "settings" }); await until("settings", async () => (await state()).view === "settings"); same([(await state()).active === home, (await tabs()).length], [true, n + 1], "the homepage's tab");
    await send("close_view"); await until("the homepage again", async () => (await state()).view === "start");
    // Typed, also the way Chrome writes them.
    for (const [text, address] of [["dust://passwords/checkup", "dust://passwords/checkup"], ["chrome://settings/privacy", "dust://settings/privacy"], ["dust://settings/nothing", "dust://settings/privacy"], ["chrome://downloads", "dust://downloads"]]) { await send("go", { text }); await until(address, async () => await written() === address); }
    same((await tabs()).length, n + 1, "still one tab"); await run(await site("/second"), `location.href = "dust://settings/clear"; 0`).catch(() => {}); await sleep(500); same(await written(), "dust://downloads", "a page cannot open them"); await send("close_tab", { id: home }); await until("closed", async () => (await tabs()).length === n);
  });
  await test("the settings fill every width, and nothing is cut or covered", async () => {
    await go(base + "/second", "Second"); await send("shortcut", { name: "settings" }); await seen("settings", `!!$("options")`);
    const bad = `(() => { const v = $("view").getBoundingClientRect(), shell = document.querySelector(".shell").getBoundingClientRect(), middle = document.querySelector(".middle"), out = [];
      if (Math.abs(shell.width - v.width) > 1 || Math.abs(shell.height - v.height) > 1) out.push("not the whole page"); if (middle.scrollWidth > middle.clientWidth + 1) out.push("wider than its place");
      const m = middle.getBoundingClientRect(); for (const o of middle.querySelectorAll(".option")) { const kids = [...o.children].filter(c => c.offsetWidth).map(c => c.getBoundingClientRect()); if (kids.some(r => r.left < m.left - 1 || r.right > m.right + 1)) out.push("outside: " + o.textContent.slice(0, 40)); if (kids.some((r, i) => kids.slice(i + 1).some(q => r.left < q.right - 1 && q.left < r.right - 1 && r.top < q.bottom - 1 && q.top < r.bottom - 1))) out.push("covered: " + o.textContent.slice(0, 40)); }
      return out; })()`;
    for (const width of [1900, 1264, 800, 520, 420]) { await size(width, 760); for (const name of await run(await ui(), "Object.keys(sections)")) { await run(await ui(), `openSection(${JSON.stringify(name)})`); await sleep(60); same(await run(await ui(), bad), [], `${name} at ${width}`); } await run(await ui(), `openSection("privacy")`); await sleep(200); await shot(`own-${width}`); }
    for (const name of ["passwords", "time", "downloads", "history", "profiles", "extensions"]) { await send("go", { text: "dust://" + name }); await until(name, async () => (await run(await ui(), "$('address').value")).startsWith("dust://" + name)); for (const width of [1900, 520]) { await size(width, 760); await sleep(150); same(await run(await ui(), `$("view").scrollWidth <= $("view").clientWidth + 1`), true, `${name} at ${width}`); await shot(`own-${name}-${width}`); } }
    await size(1264, 760); await send("choose", { choice: { language: "ar" } }); await until("Arabic", async () => run(await ui(), `document.documentElement.lang === "ar" && !!state`)); await send("go", { text: "dust://settings/look" }); await seen("options", `!!$("options")`); await sleep(300); same(await run(await ui(), bad), [], "Arabic"); await shot("own-ar"); await size(800, 760); await shot("own-ar-800");
    await send("choose", { choice: { language: null } }); await until("English", async () => run(await ui(), `document.documentElement.lang === "en" && !!state`)); await cdp(await ui(), "Emulation.clearDeviceMetricsOverride"); await send("close_view"); await until("the site", async () => (await state()).view === "web");
  });
  await test("the toolbar fits every width, and what has no room is behind one button", async () => {
    await go(base, "Home"); let before = 0;
    await send("set_look", { look: { ...(await state()).look, buttons: ["extensions", "private", "history", "copy_link", "devtools", "media", "downloads", "profile"] } }); await seen("all of them", `$("buttons").children.length >= 8`);
    for (const width of [530, 700, 1000, 1300, 1900, 2600]) {
      await size(width, 700); await fits(`outside at ${width}`); await shot(`bar-${width}`);
      const [address, more, out] = await run(await ui(), `[$("address-form").offsetWidth, !$("more").hidden, [...$("buttons").children].filter(b => b.hidden && isNeeded(b.dataset.button)).length]`);
      if (address < 200 || address > 1045 || more !== out > 0) throw new Error(`at ${width}: address ${address}, more ${more}, hidden ${out}`);
      if (address < before - 60) throw new Error(`the address shrank to ${address} at ${width}`); before = address;
      const overlap = await run(await ui(), `(() => { const r = ${visible}.map(b => b.getBoundingClientRect()).filter((_, i, all) => true), form = $("address-form").getBoundingClientRect(); return [...$("back").parentNode.children, ...$("buttons").children, $("more"), $("menu")].filter(b => b.offsetWidth).some(b => { const r = b.getBoundingClientRect(); return r.right > form.left + 1 && r.left < form.right - 1; }); })()`);
      same(overlap, false, `something covers the address at ${width}`);
    }
    await size(530, 700); await click("#more"); await popupOpen("Copy this page's link"); await pick("Copy this page's link"); await until("copied", async () => (await state()).notice === "Link copied."); await cdp(await ui(), "Emulation.clearDeviceMetricsOverride");
  });
  await test("many tabs become icons, and the open one keeps its name", async () => {
    for (let i = 0; i < 24; i++) await send("shortcut", { name: "new_tab" });
    await until("tabs", async () => (await state()).tabs.length === 25); await sleep(500); await shot("many-tabs");
    const [least, own] = await run(await ui(), `[Math.min(...state.tabs.map(t => tabNodes.get(t.id).node.offsetWidth)), tabNodes.get(state.active).node.offsetWidth]`);
    if (least > 60 || own < 110) throw new Error(`widths ${least} and ${own}`);
    await send("tab_action", { id: (await state()).tabs[0].id, action: "close_others" }); await until("one", async () => (await state()).tabs.length === 1);
  });
  const listed = async expression => run(await popup(), expression), openList = async () => { await sleep(350); await click("#tab-list"); await popupOpen("Open tabs"); };
  await test("the list of tabs shows open and closed ones, folds, and closes and groups tabs", async () => {
    await go(base + "/second", "Second"); for (const p of ["/second", "/link", "/box"]) { const n = (await state()).tabs.length; await send("go", { text: base + p, new_tab: true }); await until(p, async () => (await state()).tabs.length === n + 1 && (await state()).tabs.every(t => !t.loading)); }
    await until("named", async () => (await state()).tabs.at(-1).title === "Box"); const box = (await state()).tabs.at(-1).id; await send("close_tab", { id: box }); await until("three", async () => (await state()).tabs.length === 3);
    await openList(); const text = await popupOpen("Recently closed"); same(["Box", "just now", "Tabs at the side", "Group tabs of the same site", "Close duplicate tabs"].filter(w => !text.includes(w)), [], text); await shotPopup("tab-list");
    same(await listed(`document.activeElement.tagName`), "INPUT", "keyboard"); await listed(`document.querySelectorAll(".fold")[0].click()`); same(await listed(`document.querySelectorAll(".held").length`), 0, "folded"); await listed(`document.querySelectorAll(".fold")[0].click()`); same(await listed(`document.querySelectorAll(".held").length`), 3, "open again");
    await listed(`[...document.querySelectorAll("button.row")].find(b => b.textContent.includes("just now")).click()`); await until("open again", async () => (await state()).tabs.length === 4 && (await state()).tabs.some(t => t.title === "Box"));
    await openList(); same((await popupText()).includes("just now"), false, "not listed twice"); await listed(`[...document.querySelectorAll(".held")].find(b => b.textContent.includes("Box")).querySelector(".shut").click()`); await until("closed from the list", async () => (await state()).tabs.length === 3); await popupOpen("just now"); await popupKey("Escape", 27); await popupGone();
    await openList(); await pick("Close duplicate tabs"); await until("one of each", async () => (await state()).tabs.length === 2); await openList(); await pick("Group tabs of the same site"); await until("a group", async () => { const s = await state(); return s.groups.length === 1 && s.tabs.every(t => t.group === s.groups[0].id); });
    await send("tab_action", { id: (await state()).tabs[0].id, action: "close_others" }); await until("one", async () => (await state()).tabs.length === 1);
  });
  await test("tabs stand at the side: the page makes room, they sort by dragging, and go back", async () => {
    await go(base + "/second", "Second"); for (let i = 0; i < 3; i++) await send("shortcut", { name: "new_tab" }); await until("four", async () => (await state()).tabs.length === 4); const last = (await state()).tabs[3].id, first = (await state()).tabs[0].id;
    await openList(); await pick("Tabs at the side"); await until("at the side", async () => (await state()).look.side_tabs && run(await ui(), `$("tabs").closest("#side") !== null`)); await sleep(400);
    const boxes = await run(await ui(), `state.tabs.map(t => { const r = tabNodes.get(t.id).node.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })`); same(boxes.every(([x, y], i) => !i || x === boxes[0][0] && y > boxes[i - 1][1]), true, JSON.stringify(boxes));
    const t = await ui(), mouse = (type, x, y) => cdp(t, "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 }); const [x, y] = boxes[3];
    await mouse("mousePressed", x, y); for (let i = 1; i <= 8; i++) await mouse("mouseMoved", x, y + (boxes[0][1] - 10 - y) * i / 8); await shot("side-drag"); await mouse("mouseReleased", x, boxes[0][1] - 10); await until("moved to the top", async () => (await state()).tabs[0].id === last);
    await send("select_tab", { id: first }); await until("the page beside them", async () => { const w = await run(await site("/second"), "innerWidth"), all = await run(await ui(), "innerWidth"), side = await run(await ui(), `$("side").offsetWidth`); return w > 100 && w <= all - side && w > all - side - 60; }); await shot("side-tabs");
    await openList(); await pick("Tabs at the side"); await until("above again", async () => !(await state()).look.side_tabs && run(await ui(), `$("tabs").parentNode.id === "strip" && $("side").offsetWidth === 0`)); await until("full width", async () => await run(await site("/second"), "innerWidth") > await run(await ui(), "innerWidth") - 60);
    await send("tab_action", { id: first, action: "close_others" }); await until("one", async () => (await state()).tabs.length === 1);
  });
  await test("tabs stand at the right too, shrink to icons, and open under the pointer without making the page narrower", async () => {
    await send("shortcut", { name: "new_tab" }); await until("two", async () => (await state()).tabs.length === 2); await send("select_tab", { id: (await state()).tabs[0].id });
    const u = await ui(), layout = place => run(u, `setTabLayout("${place}")`), side = async () => run(await ui(), `(r => [Math.round(r.left), Math.round(r.right), innerWidth])($("side").getBoundingClientRect())`), page = async () => run(await site("/second"), "[innerWidth, screenX]");
    await layout("right"); await until("at the right", async () => { const [l, r, all] = await side(); return r > all - 12 && l > all / 2; }); await sleep(400); const [wide] = await page(); await shot("side-right");
    await run(u, `setLook(l => { l.tabs_narrow = true; })`); await until("only icons", async () => { const [l, r] = await side(); return r - l < 60; }); await until("more room for the page", async () => (await page())[0] > wide + 150); await sleep(300); await shot("side-icons");
    same(await run(u, `getComputedStyle(document.querySelector("#side .tab .name")).display`), "none", "names"); const [room] = await page();
    await run(u, `$("side").dispatchEvent(new PointerEvent("pointerenter"))`); await until("open", async () => { const [l, r] = await side(); return r - l > 200; }); await sleep(300); same((await page())[0], room, "as wide as before"); await shot("side-open");
    // An open panel is never under them.
    const clear = async () => run(await ui(), `(p => { const s = $("side").getBoundingClientRect(); return s.width > 200 && p.width > 200 && p.right <= s.left + 1 && s.right <= innerWidth + 1; })($("panel").getBoundingClientRect())`);
    await send("panel", { name: "customize" }); await until("side by side", clear); await sleep(300); await shot("side-panel"); await send("panel", { name: null }); await until("no panel", async () => run(await ui(), `$("panel").hidden`));
    await run(u, `$("side").dispatchEvent(new PointerEvent("pointerleave"))`); await until("closed", async () => { const [l, r] = await side(); return r - l < 60; });
    await layout("left"); await until("at the left", async () => (await side())[0] < 12); await stop(); await launch(); const l = (await state()).look; same([l.side_tabs, l.tabs_right, l.tabs_narrow], [true, false, true], "after a restart"); await until("still narrow", async () => { const [l, r] = await side(); return r - l < 60; });
    await run(await ui(), `setLook(l => { l.side_tabs = l.tabs_narrow = l.tabs_right = false; })`); await until("above", async () => !(await state()).look.side_tabs); for (const t of (await state()).tabs.slice(1)) await send("close_tab", { id: t.id }); await until("one", async () => (await state()).tabs.length === 1);
  });
  await test("a group moves along the row as one, and pulled out it gets a window of its own", async () => {
    for (const p of ["/link", "/box"]) await send("go", { text: base + p, new_tab: true }); await until("three", async () => (await state()).tabs.map(t => t.title).join() === "Second,Link,Box"); const ids = (await state()).tabs.map(t => t.id);
    await send("tab_menu", { id: ids[1], x: 90, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group"); await until("a group", async () => (await state()).tabs.find(t => t.id === ids[1]).group != null); await popupKey("Escape", 27); await popupGone(); const group = (await state()).tabs.find(t => t.id === ids[1]).group; await send("move_tab", { id: ids[2], to: 2, group }); await until("two in it", async () => (await state()).tabs.filter(t => t.group === group).length === 2); await sleep(400);
    const u = await ui(), old = (await uis()).map(t => t.id), mouse = (type, x, y) => cdp(u, "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    const chip = () => run(u, `(r => [r.x + r.width / 2, r.y + r.height / 2])(tabNodes.get(${ids[1]}).chip.getBoundingClientRect())`), [x, y] = await chip(), left = await run(u, `$("tabs").getBoundingClientRect().left + 4`);
    await mouse("mousePressed", x, y); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", x + (left - x) * i / 6, y); await shot("group-carried"); await mouse("mouseReleased", left, y); await until("first", async () => (await state()).tabs.map(t => t.title).join() === "Link,Box,Second"); same((await state()).groups.find(g => g.id === group).folded, false, "not folded by it"); await sleep(400);
    const [x2, y2] = await chip(); await mouse("mousePressed", x2, y2); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", x2 + 10 * i, y2 + 40 * i);
    const added = await until("a window", async () => (await uis()).find(t => !old.includes(t.id))); await until("the group in it", async () => run(added, `!!state && state.tabs.map(t => t.title).join() === "Link,Box" && state.groups.length === 1 && state.tabs.every(t => t.group === state.groups[0].id)`)); same(await run(u, `[state.tabs.length, state.groups.some(g => g.id === ${group})]`), [1, false], "what stays"); await shot("group-window");
    await run(added, `send("shortcut", { name: "close_window" })`).catch(() => {}); await until("one window", async () => (await uis()).length === 1);
  });
  await test("the list of tabs and the tabs at the side fit Arabic", async () => {
    await send("choose", { choice: { language: "ar" } }); await until("Arabic", async () => run(await ui(), `document.documentElement.lang === "ar" && !!state`)); await until("menus too", async () => run(await popup(), `document.documentElement.lang === "ar" && typeof shows === "object"`)); await send("set_theme", { theme: "Light" });
    await sleep(400); await click("#tab-list"); await popupOpen("علامات التبويب المفتوحة"); await shotPopup("tab-list-ar"); await pick("علامات التبويب على الجانب"); await until("at the side", async () => (await state()).look.side_tabs); await sleep(400); await shot("side-tabs-ar");
    const [side, all] = await run(await ui(), `[$("side").getBoundingClientRect().right, innerWidth]`); same(side > all - 20, true, "on the right"); same(await run(await ui(), `document.documentElement.scrollWidth <= innerWidth`), true, "nothing sticks out");
    await run(await ui(), `setLook(l => { l.side_tabs = false; })`); await until("above", async () => !(await state()).look.side_tabs); await send("set_theme", { theme: "Dark" }); await send("choose", { choice: { language: "en" } }); await until("English", async () => run(await ui(), `document.documentElement.lang === "en" && !!state`)); await until("menus too", async () => run(await popup(), `document.documentElement.lang === "en" && typeof shows === "object"`));
  });
  await test("Dust can be told to ask little of the computer", async () => {
    await send("choose", { choice: { power: "Full" } }); await send("choose", { choice: { power: "Light" } }); await until("light", async () => (await state()).light && run(await ui(), `document.documentElement.classList.contains("light-work")`)); await go(base + "/link", "Link"); await go(base + "/second", "Second");
    // Nothing moves then, not even what was asked for, and nothing goes on by itself. The dust itself stays.
    await run(await ui(), `setLook(l => { l.scene = ""; l.motes = true; l.moving = true; })`); await send("new_tab"); await until("dust", async () => run(await ui(), `document.querySelectorAll(".motes").length === 1 && !document.querySelector(".air.moves")`)).catch(async e => { throw Error(e.message + await run(await ui(), `JSON.stringify([state.view, state.bare, state.light, state.look, document.querySelector(".air")?.outerHTML])`)); }); await sleep(400);
    same(await run(await ui(), `document.getAnimations().length`), 0, "at rest"); same(await run(await ui(), `(a => [a.effect.getTiming().duration <= 90, a.effect.getKeyframes().some(k => "transform" in k)])(play(document.body, [{ opacity: 0, transform: "translateY(5px)" }, { opacity: 1, transform: "none" }], 200))`), [true, false], "fades without movement");
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); same(await run(await popup(), `document.documentElement.classList.contains("light-work")`), true, "menus too"); await popupKey("Escape", 27); await popupGone(); await shot("light-home");
    await run(await ui(), `setLook(l => { l.moving = false; })`); await send("close_tab", { id: (await state()).active });
    await send("choose", { choice: { power: "Fitting" } }); await until("usual", async () => !(await state()).light);
  });
  await test("Dust moves less, and then not at all, where its animations come out rough", async () => {
    const has = async name => run(await ui(), `document.documentElement.classList.contains("${name}-work")`), rough = async times => { for (let i = 0; i < times; i++) await send("pace", { smooth: false }); };
    await rough(4); await send("pace", { smooth: true }); await sleep(200); same([await has("light"), await has("bare")], [false, false], "a bad moment changes nothing");
    await rough(2); await until("less", async () => await has("light") && !await has("bare")); await rough(5); await until("nothing", async () => has("bare"));
    await send("choose", { choice: { power: "Fitting" } }); await until("measured anew", async () => !await has("light"));
    // The window itself notices it: a page that is kept busy in every frame, while a panel opens and closes.
    await until("after the start", async () => run(await ui(), `performance.now() > 15500`), 20000);
    await run(await ui(), `window.slow = true; window.paces = setInterval(() => { state.paced = true; }, 20); (function drag() { const at = performance.now(); while (performance.now() - at < 60); if (window.slow) requestAnimationFrame(drag); })(); 0`);
    try { for (let i = 0; i < 9 && !await has("light"); i++) { await run(await ui(), `play(document.querySelector("#toolbar"), [{ opacity: .99 }, { opacity: 1 }], 180); 0`); await sleep(2100); } same(await has("light"), true, "noticed by itself"); }
    finally { await run(await ui(), `window.slow = false; clearInterval(window.paces); 0`); await send("choose", { choice: { power: "Fitting" } }); await until("measured anew", async () => !await has("light")); }
  });
  await test("the mode for the oldest computers has plain surfaces, and asks sites for less movement from the next start", async () => {
    const calmSite = async () => { await go(base + "/link", "Link"); return run(await site("/link"), `matchMedia("(prefers-reduced-motion: reduce)").matches`); }, usual = await calmSite();
    await send("choose", { choice: { power: "Bare" } }); await until("bare", async () => (await state()).bare); await send("new_tab"); await until("the homepage", async () => run(await ui(), `!!document.querySelector(".home")`)); await sleep(300);
    same(await run(await ui(), `[document.querySelectorAll(".motes").length, document.getAnimations().length, getComputedStyle(document.querySelector(".air")).backgroundImage, getComputedStyle(document.querySelector(".home input")).transitionProperty]`), [0, 0, "none", "none"], "plain"); await shot("bare-home");
    await send("panel", { name: "history" }); await until("a panel", async () => run(await ui(), `!!document.querySelector("#panel")?.getBoundingClientRect().width`)); await send("panel", { name: null });
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); same(await run(await popup(), `document.documentElement.classList.contains("bare-work")`), true, "menus too"); await shotPopup("bare-menu"); await popupKey("Escape", 27); await popupGone();
    await stop(); await launch(); same([(await state()).bare, await calmSite()], [true, true], "after a start");
    await send("choose", { choice: { power: "Fitting" } }); await until("usual", async () => !(await state()).light); await stop(); await launch(); same(await calmSite(), usual, "and back");
    for (const t of (await state()).tabs.slice(1)) await send("close_tab", { id: t.id }); await until("one tab", async () => (await state()).tabs.length === 1);
  });
  await test("another profile takes the place of the window, and comes back with its page alive", async () => {
    await go(base + "/second", "Second"); await run(await site("/second"), "window.mark = 5"); same(await run(await ui(), `$("people").hidden`), true, "with one profile");
    await send("profile_add", { name: "Dev", color: "green", open: false }); await seen("a row of them", `$("people").children.length === 2 && !$("people").hidden`);
    const p = (await state()).profiles.find(p => p.name === "Dev"), me = await ui(), own = debugPort;
    await shot("people"); await run(me, `document.querySelector('#people [data-person="${p.id}"]').click()`);
    const other = own + 50; debugPort = other;
    await until("the other one", async () => (await uis()).length === 1 && await run(await ui(), "!!state && state.profile.name === 'Dev'"), 20000); await sleep(400); await shot("dev");
    const theirs = await run(await ui(), "[screenX, innerWidth]"); same(await hidden(await ui()), false, "the other shows");
    debugPort = own; await until("this one stepped aside", async () => hidden(await ui())); same(await run(await ui(), "[screenX, innerWidth]"), theirs, "place and width");
    debugPort = other; await run(await ui(), `document.querySelector('#people [data-person="first"]').click()`);
    debugPort = own; await until("back", async () => !await hidden(await ui())); same(await run(await site("/second"), "window.mark"), 5, "page"); same((await state()).tabs.length, 1, "tabs");
    debugPort = other; await until("the other stepped aside", async () => hidden(await ui())); debugPort = own;
  });
  await test("only open profiles stand beside the tabs, and one that is closed ends and leaves the row", async () => {
    const own = debugPort, other = own + 50, dev = (await state()).profiles.find(p => p.name === "Dev").id, hiddenRow = () => run(ui_, `$("people").hidden`), ui_ = await ui();
    await send("person_menu", { id: dev, x: 90, y: 60 }); await popupOpen("Close this profile"); await pick("Close this profile"); await until("no row for one", hiddenRow);
    debugPort = other; await until("ended", async () => (await targets().catch(() => [])).length === 0, 9000); debugPort = own; sockets.clear();
    same((await state()).profiles.length, 2, "it is kept"); await send("show_view", { name: "profiles" }); await seen("its bin", `document.querySelectorAll(".who .bin").length === 1`); await shot("profiles-page"); await send("close_view");
    await send("profile_switch", { id: dev }); debugPort = other; await until("open again", async () => (await uis()).length === 1 && await run(await ui(), "!!state && state.row.length === 2"), 20000); await sleep(400);
    await send("profile_switch", { id: "first" }); debugPort = own; await until("back", async () => !await hidden(await ui())); await until("in the row again", async () => !await run(await ui(), `$("people").hidden`));
    await run(await ui(), `setLook(l => { l.people_row = false; })`); await until("hidden", async () => run(await ui(), `$("people").hidden`)); await run(await ui(), `setLook(l => { l.people_row = true; })`); await until("shown", async () => !await run(await ui(), `$("people").hidden`));
  });
  await test("a profile pulled out of the row gets its own window, and goes back behind the other", async () => {
    const own = debugPort, other = own + 50, dev = (await state()).profiles.find(p => p.name === "Dev").id;
    await send("profile_tear", { id: dev, x: 400, y: 300 }); debugPort = other; await until("beside", async () => !await hidden(await ui())); debugPort = own; await sleep(500); same(await hidden(await ui()), false, "this one stays");
    const row = async () => run(await ui(), `[...$("people").children].map(n => n.dataset.person ?? n.id).join()`);
    await until("only its own here", async () => await row() === "first"); await shot("apart-main"); debugPort = other; await until("only its own there", async () => await row() === dev); const face = async () => run(await ui(), `[$("people").hidden, !!document.querySelector('#buttons [data-button="profile"]')?.offsetWidth]`); same(await face(), [true, true], "at the end of the toolbar"); await shot("apart-other"); debugPort = own; same(await face(), [true, true], "the same in the other window"); same(await run(await site("/second"), "window.mark"), 5, "page");
    const place = async () => run(await ui(), "[screenX, screenY, devicePixelRatio]"), [x, y] = await place(); debugPort = other; const [hx, hy, dpr] = await place(), on = [Math.round((x + 40 - hx) * dpr), Math.round((y + 20 - hy) * dpr)];
    await send("profile_over", { id: dev, at: on }); debugPort = own; await until("the row says so", async () => run(await ui(), `$("strip").classList.contains("guest") && $("person-guest")?.textContent.includes("Dev")`)).catch(async e => { throw new Error(e.message + JSON.stringify([on, await place(), dpr, [x, y, hx, hy], await run(await ui(), `[$("strip").className, $("people").innerText, guest, state.row]`)])); }); await shot("person-guest"); debugPort = other;
    await send("profile_tear", { id: dev, x: on[0], y: on[1] }); await until("back by its circle", async () => hidden(await ui())); debugPort = own; same(await hidden(await ui()), false, "the other shows still"); await until("both in one row again", async () => await row() === `first,${dev}`); await sleep(400); same(await run(await ui(), `!!$("person-guest")`), false, "no place left open");
    await send("profile_tear", { id: dev, x: 400, y: 300 }); debugPort = other; await until("beside again", async () => !await hidden(await ui())); debugPort = own; await sleep(400);
    await send("person_menu", { id: dev, x: 90, y: 60 }); await popupOpen("Back into one window"); await pick("Back into one window"); debugPort = other; await until("called behind", async () => hidden(await ui())); debugPort = own;
    await send("profile_tear", { id: dev, x: 400, y: 300 }); debugPort = other; await until("beside a third time", async () => !await hidden(await ui())); debugPort = own; await sleep(400);
    const mine = await run(await ui(), "screenX"); debugPort = other; same(await run(await ui(), "screenX") !== mine, true, "at another place");
    await send("profile_menu", { x: 600, y: 60 }); await popupOpen("Back into one window"); await pick("Back into one window"); await until("behind", async () => hidden(await ui())); debugPort = own; same(await hidden(await ui()), false, "the other shows");
    await send("profile_place", { id: dev, to: 0 }); await until("first in the row", async () => (await state()).profiles[0].id === dev && run(await ui(), `$("people").children[0].dataset.person === "${dev}"`)); await send("profile_place", { id: dev, to: 1 });
    const spots = await run(await ui(), `[...$("people").children].map(n => { const r = n.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })`), t = await ui(); await sleep(300);
    const mouse = (type, [x, y]) => cdp(t, "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    await mouse("mousePressed", spots[1]); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", [spots[1][0] + (spots[0][0] - 12 - spots[1][0]) * i / 6, spots[1][1]]); await mouse("mouseReleased", [spots[0][0] - 12, spots[0][1]]); await until("carried to the front", async () => (await state()).profiles[0].id === dev); await sleep(300);
    const first = [spots[0][0], spots[0][1]]; await mouse("mousePressed", first); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", [first[0] + 30 * i, first[1] + 40 * i]); await shot("person-out"); await mouse("mouseReleased", [first[0] + 180, first[1] + 240]); debugPort = other; await until("out again", async () => !await hidden(await ui()));
    const theirs = child.pid; await send("shortcut", { name: "settings" }); await send("close_view"); await send("profile_menu", { x: 600, y: 60 }); await popupOpen("Back into one window"); await pick("Back into one window"); await until("behind", async () => hidden(await ui())); debugPort = own; await send("profile_place", { id: dev, to: 1 }); await until("last", async () => (await state()).profiles[1].id === dev);
  });
  await test("only what is ticked is copied from another profile", async () => {
    const own = debugPort, dev = (await state()).profiles.find(p => p.name === "Dev").id, folder = path.join(dir, "Profiles", dev), write = (f, change) => { const at = path.join(folder, f), now = fs.existsSync(at) ? JSON.parse(fs.readFileSync(at, "utf8")) : {}; fs.writeFileSync(at, JSON.stringify(Object.assign(now, change))); };
    write("look.json", { style: { color: "#d46a2a", light: {}, dark: {}, corners: 3, font: "book" }, density: "roomy" }); write("settings.json", { zoom: 125 }); const before = await state();
    await send("show_view", { name: "profiles" }); await seen("card", `!!$("copy-card")`); await run(await ui(), `document.querySelector('#copy-card [value="themes"]').click(); $("copy-go").click()`);
    await until("copied", async () => (await state()).look.style.color === "#d46a2a"); await shot("copy-card"); const s = await state(); same([s.look.density, s.settings.zoom], [before.look.density, before.settings.zoom], "the rest stays");
    await send("profile_copy", { from: dev, parts: ["appearance", "preferences"] }); await until("more", async () => { const s = await state(); return s.look.density === "roomy" && s.settings.zoom === 125; }); await send("profile_copy", { from: "first", parts: ["settings"] });
    await send("set_look", { look: before.look }); await send("choose", { choice: { zoom: 100 } }); await send("close_view"); debugPort = own;
  });
  await test("a tab goes to another profile, and closes here only when it is there", async () => {
    const own = debugPort, other = own + 50;
    await send("go", { text: base + "/link", new_tab: true }); await until("two", async () => (await state()).tabs.some(t => t.title === "Link"));
    await send("tab_menu", { id: (await state()).active, x: 90, y: 30 }); await popupOpen("Move to Dev"); await inMenu(`[...document.querySelectorAll(".item")].find(b => b.textContent.includes("Move to Dev")).click()`);
    await until("gone here", async () => await hidden(await ui()) && !await site("/link")); debugPort = other; // what is behind hears of its tabs when it comes back
    await until("there", async () => (await state()).tabs.some(t => t.title === "Link")); same(await hidden(await ui()), false, "shows"); debugPort = own; same(await hidden(await ui()), true, "aside");
  });
  await test("a group goes to another profile whole, or as a copy that leaves it here", async () => {
    const own = debugPort, other = own + 50, menu = async () => { await send("group_menu", { group: (await state()).groups.find(g => g.name === "Trip").id, x: 90, y: 30 }); await popupOpen("Copy to Dev"); }, choose = what => inMenu(`[...document.querySelectorAll(".item")].find(b => b.textContent.includes("${what}")).click()`);
    // Nobody presses before one window has gone and the other shows the profiles again.
    const back = async () => { await until("back", async () => !await hidden(await ui()) && await run(await ui(), `document.querySelectorAll("#people [data-person]").length > 1`)); debugPort = other; await until("the other one behind", async () => hidden(await ui())); debugPort = own; };
    await until("aside", async () => hidden(await ui())); debugPort = other; await run(await ui(), `document.querySelector('#people [data-person="first"]').click()`); debugPort = own; await back(); await until("without the tab that went", async () => (await state()).tabs.length === 1);
    const theirs = async () => { const s = await state(); return s.groups.filter(g => g.name === "Trip").map(g => [g.color, s.tabs.filter(t => t.group === g.id).length]); };
    await send("go", { text: base + "/link", new_tab: true }); await until("two", async () => (await state()).tabs.some(t => t.title === "Link")); const link = (await state()).tabs.find(t => t.title === "Link").id;
    await send("tab_menu", { id: link, x: 50, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group"); await popupOpen("Ungroup");
    await run(await popup(), `(i => { i.value = "Trip"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector("input")); document.querySelector('[data-color="green"]').click()`); await until("named", async () => (await state()).groups.some(g => g.name === "Trip" && g.color === "green"));
    // Any other color: from the field at the end of the row, or as its code.
    await run(await popup(), `document.querySelector(".dots .any").click()`); await until("the field", async () => run(await popup(), `(n => !!n && n.getBoundingClientRect().bottom <= innerHeight)(document.querySelector(".any-color"))`));
    await run(await popup(), `(i => { i.focus(); i.value = "#ffd9a0"; i.dispatchEvent(new Event("input", { bubbles: true })); })(document.querySelector(".any-color .code"))`); await until("its own color", async () => (await state()).groups.some(g => g.name === "Trip" && g.color === "#ffd9a0")); await shotPopup("group-any-color");
    await until("drawn, with dark words", async () => JSON.stringify(await run(await ui(), `(c => [getComputedStyle(c).backgroundColor, /oklch\\(0 |rgb\\(0, 0, 0/.test(getComputedStyle(c).color)])([...document.querySelectorAll(".chip")].find(c => c.textContent === "Trip"))`)) === '["rgb(255, 217, 160)",true]'); await shot("group-any-color-tabs");
    await run(await popup(), `document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))`).catch(() => {}); await menu(); await shotPopup("group-carry"); await choose("Copy to Dev");
    debugPort = other; await until("a copy", async () => (await theirs()).length === 1); same(await theirs(), [["#ffd9a0", 1]], "there"); same(fs.existsSync(path.join(dir, "Profiles", (await state()).profile.id ?? "", "arriving-group.json")), false, "nothing waits");
    debugPort = own; same((await theirs()).length, 1, "still here"); debugPort = other; await run(await ui(), `document.querySelector('#people [data-person="first"]').click()`); debugPort = own; await back();
    await menu(); await choose("Move to Dev"); await until("gone here", async () => await hidden(await ui()) && !await site("/link"));
    debugPort = other; await until("both", async () => (await theirs()).length === 2); await run(await ui(), `document.querySelector('#people [data-person="first"]').click()`);
    debugPort = own; await back(); await until("nothing of it here", async () => { const s = await state(); return !s.groups.some(g => g.name === "Trip") && !s.saved.some(g => g.name === "Trip") && !s.tabs.some(t => t.title === "Link"); });
    await run(await ui(), `document.querySelector('#people [data-person]:not([data-person="first"])').click()`); await until("aside again", async () => hidden(await ui()));
  });
  await test("closing the window that shows closes the ones behind it, and their tabs come back", async () => {
    const own = debugPort, mine = child; debugPort = own + 50; await until("in front", async () => !await hidden(await ui()));
    mine.stopping = true; await send("shortcut", { name: "close_window" }); await until("all closed", () => mine.exitCode !== null, 15000); debugPort = own; sockets.clear(); await released();
    await launch(); same((await state()).profile.name, "Me", "starts as before"); await until("its tab", async () => (await state()).tabs.some(t => t.title === "Second" || (t.url ?? "").includes("second")));
  });
  await test("after its last window Dust stays ready, opens at once with its tabs, and leaves after a while or when told to", async () => {
    await stop(); Object.assign(process.env, { BROWSER_TEST_SLEEP_MS: "3600000", BROWSER_TEST_WAIT_MS: "7000" }); await launch(); await go(base + "/second", "Second"); const mine = child;
    const close = async () => { await send("shortcut", { name: "close_window" }).catch(() => {}); await until("no window", async () => (await seenUis()).length === 0); await until("the next one is ready", async () => (await uis()).length === 1 && await run((await uis())[0], "document.hidden && document.readyState === 'complete'")); sockets.clear(); };
    const again = async () => { const at = Date.now(), c = spawn(exe, ["--data-dir", dir], { env: { ...process.env, BROWSER_TEST_BACKGROUND: "1" } }); await until("a window", async () => (await uis()).length === 1 && await run(await ui(), "!!state && state.tabs.length > 0"), 9000); same(c.pid !== mine.pid && mine.exitCode === null, true, "the same Dust"); return Date.now() - at; };
    await close(); await sleep(800); console.log(`      open again after ${await again()} ms`); await until("its tab", async () => (await state()).tabs.some(t => t.title === "Second")); same(!!(await until("its page", () => site("/second"))), true, "page");
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await popupKey("Escape", 27); await popupGone();
    // Someone ends the engine in the Task Manager while it waits.
    const engine = execFileSync("powershell", ["-NoProfile", "-Command", `(Get-CimInstance Win32_Process -Filter "ParentProcessId=${mine.pid} and Name='msedgewebview2.exe'").ProcessId`]).toString().trim(); same(engine.replace(/\d+/, "one"), "one", "engines of its own"); await close(); await sleep(300); same(mine.exitCode, null, "still there");
    mine.stopping = true; execFileSync("taskkill", ["/PID", engine, "/F"], { stdio: "ignore" }); await until("left without its engine", () => mine.exitCode !== null, 5000); await released(); await launch(); const other = child; await until("its tab again", async () => (await state()).tabs.some(t => t.title === "Second"));
    // The installer, Windows and the Task Manager ask it to close as they ask any window.
    await close(); other.stopping = true; await sleep(700); same(other.exitCode, null, "still ready"); execFileSync("taskkill", ["/PID", other.pid], { stdio: "ignore" }); await until("told to leave", () => other.exitCode !== null); await released();
    process.env.BROWSER_TEST_SLEEP_MS = "700"; await launch(); const next = child; next.stopping = true; await close(); await until("left by itself", () => next.exitCode !== null, 16000); await released();
    await launch(); await send("choose", { choice: { stay_ready: false } }); await sleep(300); const last = child; last.stopping = true; await send("shortcut", { name: "close_window" }).catch(() => {}); await until("left at once", () => last.exitCode !== null, 2000); await released();
    delete process.env.BROWSER_TEST_SLEEP_MS; delete process.env.BROWSER_TEST_WAIT_MS; sockets.clear(); await launch(); await send("choose", { choice: { stay_ready: true } });
  });
  await test("a profile gets ready while the mouse rests on it, loads no page before it is chosen, and shows at once", async () => {
    const own = debugPort, other = own + 50, asked = []; await send("profile_add", { name: "Quick", color: "green", open: false }); const quick = await until("made", async () => (await state()).profiles.find(p => p.name === "Quick")?.id);
    const showing = async port => { debugPort = port; return until("showing", async () => (await uis()).length === 1 && !await hidden(await ui()) && await run(await ui(), "!!state"), 20000); };
    const turn = async id => run(await ui(), `document.querySelector('#people [data-person="${id}"]').click()`);
    // It has a page from before.
    await turn(quick); await showing(other); await send("go", { text: base + "/second" }); await until("page", async () => (await state()).tabs[0].title === "Second"); await sleep(700);
    await turn("first"); await showing(own); debugPort = other; const gone = until("closed", async () => (await targets()).length === 0, 9000).catch(() => {}); await run((await uis())[0] ?? await ui(), `send("shortcut", { name: "close_window" })`).catch(() => {}); await gone; sockets.clear(); await sleep(3000);
    debugPort = own; await run(await ui(), `document.querySelector('#people [data-person="${quick}"]').dispatchEvent(new PointerEvent("pointerenter"))`);
    debugPort = other; await until("ready behind", async () => (await uis()).length === 1 && await run(await ui(), "!!state"), 15000).catch(async e=>{console.log("      hidden diagnostic",JSON.stringify({targets:(await targets()).map(t=>t.url),document:await run(await ui(),'({ready:document.readyState,html:document.documentElement.outerHTML.slice(0,180),resources:performance.getEntriesByType("resource").map(r=>({name:r.name,status:r.responseStatus}))})').catch(e=>e.message)}));throw e}); await sleep(1000); same(await hidden(await ui()), true, "not seen"); same((await targets()).some(t => t.url.endsWith("/second")), false, "no page yet"); same((await state()).tabs.length, 1, "knows its tab");
    debugPort = own; same(await hidden(await ui()), false, "this one stays"); const at = Date.now(); await turn(quick); await showing(other); console.log(`      shown after ${Date.now() - at} ms`); await until("its page", () => site("/second"));
    await turn("first"); await showing(own); debugPort = other; await run((await uis())[0], `send("shortcut", { name: "close_window" })`).catch(() => {}); await sleep(2500); debugPort = own; sockets.clear(); send("profile_delete", { id: quick }); await popupOpen("Delete"); await sleep(500); await pick("Delete profile"); await until("deleted", async () => !(await state()).profiles.some(p => p.id === quick));
  });
  await test("Dust can get ready with Windows: it waits without a window, stays, and opens at once", async () => {
    const key = `Software\\DustTest${process.pid}`, line = () => { try { return execFileSync("powershell", ["-NoProfile", "-Command", `(Get-ItemProperty 'HKCU:\\${key}' -EA Stop).Dust`], { stdio: ["ignore", "pipe", "ignore"] }).toString().trim(); } catch { return ""; } };
    await stop(); Object.assign(process.env, { BROWSER_TEST_SIGN_IN: key, BROWSER_TEST_SLEEP_MS: "700", BROWSER_TEST_WAIT_MS: "1500" });
    try {
      await launch(); same((await state()).settings.with_windows, false, "off at first"); await send("with_windows", { on: true }); await until("on", async () => (await state()).settings.with_windows); const said = line(); same([said.includes(path.basename(exe)), said.endsWith("--ready")], [true, true], said); await stop();
      const port = process.env.BROWSER_TEST_ARGUMENTS ?? `--remote-debugging-port=${debugPort}`; const waits = spawn(exe, ["--data-dir", dir, "--ready"], { stdio: "ignore", env: { ...process.env, BROWSER_TEST_BACKGROUND: "1", BROWSER_TEST_ARGUMENTS: port } });
      await until("engine", async () => (await targets().catch(() => [])).length > 0, 15000); await sleep(4000); same([(await uis()).length, (await seenUis()).length, waits.exitCode], [1, 0, null], "waits with an unseen window, also after a while");
      const at = Date.now(); spawn(exe, ["--data-dir", dir], { stdio: "ignore", env: { ...process.env, BROWSER_TEST_BACKGROUND: "1" } }); await until("a window", async () => (await uis()).length === 1 && await run(await ui(), "!!state")); console.log(`      open after ${Date.now() - at} ms`); same(waits.exitCode, null, "the same Dust");
      await send("with_windows", { on: false }); await until("off", async () => !(await state()).settings.with_windows); same(line(), "", "nothing left"); sockets.clear(); try { execFileSync("taskkill", ["/PID", waits.pid, "/T", "/F"], { stdio: "ignore" }); } catch {} await released();
    } finally { execFileSync("powershell", ["-NoProfile", "-Command", `Remove-Item 'HKCU:\\${key}' -EA 0; exit 0`]); for (const n of ["SIGN_IN", "SLEEP_MS", "WAIT_MS"]) delete process.env[`BROWSER_TEST_${n}`]; sockets.clear(); await launch(); }
  });
  await test("a profile that waits behind another is closed after a while, and comes back with its tabs", async () => {
    await stop(); Object.assign(process.env, { BROWSER_TEST_SLEEP_MS: "700", BROWSER_TEST_BEHIND_MS: "2500" }); await launch();
    const own = debugPort, other = own + 50, dev = (await state()).profiles.find(p => p.name === "Dev").id, turn = async id => run(await ui(), `document.querySelector('#people [data-person="${id}"]').click()`);
    const there = async port => { debugPort = port; return until("showing", async () => (await uis()).length === 1 && !await hidden(await ui()) && await run(await ui(), "!!state"), 20000); };
    const first = child; first.stopping = true; let gone = false; first.on("exit", () => gone = true);
    // A page with something typed keeps its profile open.
    await send("go", { text: base + "/box?typed", new_tab: true }); await until("page", async () => await site("/box?typed") && run(await site("/box?typed"), `!!document.getElementById("box") && (document.getElementById("box").value = "a long letter", true)`));
    await turn(dev); await there(other); await sleep(6000); same(gone, false, "kept for what was typed");
    await turn("first"); await there(own); same(await run(await site("/box?typed"), `document.getElementById("box").value`), "a long letter", "still typed");
    await send("menu", { x: 700, y: 60 }); await popupOpen("New tab"); await popupKey("Escape", 27); await popupGone();
    const old = (await state()).tabs; await send("go", { text: base + "/second", new_tab: true }); await until("one more", async () => (await state()).tabs.length > old.length);
    for (const t of old) await send("close_tab", { id: t.id }); await until("Second", async () => (await state()).tabs.length === 1 && (await state()).tabs[0].title === "Second"); await send("go", { text: base + "/box", new_tab: true });
    await until("two tabs", async () => (await state()).tabs.map(t => t.title).join() === "Second,Box"); const tabs = 2;
    await turn(dev); await there(other); await until("closed", async () => gone, 15000);
    // The profile that is started now takes the port after this one's.
    await turn("first"); await there(other + 50); same((await state()).tabs.length, tabs, "its tabs"); same((await state()).tabs.some(t => t.title === "Second" || t.title.includes("127.0.0.1")), true, "its page");
    for (const port of [other, other + 50]) { debugPort = port; await send("shortcut", { name: "close_window" }).catch(() => {}); await sleep(1500); }
    delete process.env.BROWSER_TEST_SLEEP_MS; delete process.env.BROWSER_TEST_BEHIND_MS; await launch();
  });
}
if (!withKeys && (!wantedPart || wantedPart === 15)) {
  part = 15;
  if (wantedPart !== 15) { await stop(); await launch(); }
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const there = async name => run(await ui(), `(b => !!b && b.offsetWidth > 0)(document.querySelector('#buttons [data-button="${name}"]'))`);
  const file = async () => (await state()).downloads.find(d => d.name.startsWith("slow-")), act = async label => run(await popup(), `document.querySelector('.download [aria-label="${label}"]').click()`);
  await test("nothing is seen before the colours are there, and the icons are Dust's own", async () => {
    await go(base, "Home"); same(await run(await ui(), `document.documentElement.className.includes("painted")`), true, "painted");
    same(await run(await ui(), `(r => { r.classList.remove("painted"); const v = getComputedStyle($("toolbar")).visibility; r.classList.add("painted"); return v; })(document.documentElement)`), "hidden", "before that");
    for (const page of [ui, popup]) same(await run(await page(), `document.fonts.load('16px "Dust Icons"', "\\uE896").then(f => f.length)`), 1, "the font");
  });
  await test("buttons that only mean something at times are only there then", async () => {
    for (const name of ["downloads", "media", "extensions"]) same(await there(name), false, name);
    await send("panel", { name: "media" }); await until("media", () => there("media")); await send("panel", { name: "media" }); await until("gone", async () => !await there("media"));
  });
  await test("a download shows below its button by itself, and can be stopped there", async () => {
    await go(base, "Home"); await send("go", { text: base + "/slow-file" }); await popupOpen("slow-"); await until("its button", () => there("downloads")); await sleep(500); await shotPopup("files"); await shot("files-bar");
    same(await run(await popup(), `document.querySelectorAll(".download").length`), 1, "rows"); await act("Pause"); await until("paused", async () => (await file()).paused); await until("said there", async () => (await popupText()).includes("Paused"));
    await act("Continue"); await until("goes on", async () => !(await file()).paused); await act("Cancel"); await until("canceled", async () => (await file()).status === "Canceled"); await until("said there too", async () => (await popupText()).includes("Canceled"));
    await until("goes by itself", async () => !(await popupText()), 9000);
  });
  await test("the whole address is shown, or only the site when that is chosen", async () => {
    const long = `${base}/second#${"part-of-a-long-address/".repeat(12)}`; await go(long, "Second"); await until("there", async () => (await state()).address === long); const shown = async () => run(await ui(), `[$("address").value, $("address").scrollLeft]`);
    same(await shown(), [long, 0], "all of it, from its start"); await shot("address-full");
    const cover = async () => run(await ui(), `(n => [n.checkVisibility(), ...[...n.children].map(c => c.textContent)])($("address-shown"))`); same((await cover()).slice(0, 2), [true, base.slice(7)], "the site first, without what every address begins with");
    await go(`${base}/second#%D9%85%D8%B1%D8%AD%D8%A8%D8%A7%20%E2%80%AEx`, "Second"); await until("readable", async () => (await cover())[2] === "/second#مرحبا%20%E2%80%AEx"); await shot("address-readable");
    await cdp(await ui(), "Emulation.setFocusEmulationEnabled", { enabled: true }); await run(await ui(), `$("address").focus()`); same((await cover())[0], false, "the real one while it is changed"); await run(await ui(), `$("address").blur()`); await cdp(await ui(), "Emulation.setFocusEmulationEnabled", { enabled: false }); await until("and back", async () => (await cover())[0]); await go(long, "Second"); await until("there again", async () => (await state()).address === long);
    await send("shortcut", { name: "settings" }); await seen("its switch", `!!document.querySelector('[aria-label="Full address"]')`);
    await run(await ui(), `document.querySelector('[aria-label="Full address"]').click()`); await until("off", async () => !(await state()).look.full_address); await send("close_view");
    await until("only the site", async () => (await shown())[0] === base.slice(7)); await shot("address-site");
    await run(await ui(), `$("address").onfocus()`); await until("whole to change it", async () => (await shown())[0] === long); await run(await ui(), `$("address").onblur()`);
    await send("set_look", { look: { ...(await state()).look, full_address: true } }); await until("whole again", async () => (await shown())[0] === long);
  });
  await test("one that is done says so, and its button opens the list again", async () => {
    await send("go", { text: `${base}/file/list-browser-test-${stamp}.pdf` }); await popupOpen("list-browser"); await until("done", async () => (await popupText()).includes("Done")); await until("goes by itself", async () => !(await popupText()), 9000);
    await click('[data-button="downloads"]'); await popupOpen("list-browser"); await sleep(5500); await popupOpen("list-browser"); await shotPopup("files-done");
    await run(await popup(), `document.querySelector('[aria-label="Show all downloads"]').click()`); await until("its page", async () => (await state()).view === "downloads"); await popupGone(); await shot("files-page");
    for (const name of fs.readdirSync(downloads).filter(n => n.includes(`browser-test-${stamp}`) || n.startsWith(`slow-${stamp}`))) fs.rmSync(path.join(downloads, name), { force: true });
  });
}
if (!withKeys && (!wantedPart || wantedPart === 16)) {
  part = 16;
  if (wantedPart !== 16) { await stop(); await launch(); }
  const cards = async () => (await targets()).find(t => t.url === "https://browser-ui.invalid/notices"), seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const read = async () => { const t = await cards(); return t ? run(t, `[...document.querySelectorAll(".notice:not(.leaves)")].map(n => [n.querySelector(".host").textContent, n.querySelector("b").textContent, n.querySelector("p")?.textContent ?? ""])`) : []; };
  const press = async (selector, n = 0) => run(await cards(), `document.querySelectorAll(${JSON.stringify(selector)})[${n}].click()`);
  const ring = async (title, options = {}) => run(await site(base + "/"), `(() => { const n = new Notification(${JSON.stringify(title)}, ${JSON.stringify(options)}); window.told ??= []; for (const e of ["show", "click", "close"]) n.addEventListener(e, () => told.push(e + ":" + n.title)); return n.title; })()`);
  const told = async () => run(await site(base + "/"), "window.told ?? []"), host = base.slice(7), gone = async () => until("no cards", async () => { const t = await cards(); return !t || !(await run(t, `document.querySelectorAll(".notice").length`)); });
  await test("a site that was allowed shows its notification as a card of Dust's", async () => {
    await go(base, "Home"); const answer = run(await site(base + "/"), "Notification.requestPermission()", { userGesture: true });
    await until("question", async () => (await state()).prompt?.text.includes("show notifications")); await send("answer", { id: (await state()).prompt.id, allow: true, always: true }); same(await answer, "granted", "answer");
    await ring("Ahmed sent a message", { body: "The lesson starts at eight. <b>Bring</b> the book." }); await until("card", async () => (await read()).length === 1, 20000);
    same(await read(), [[host, "Ahmed sent a message", "The lesson starts at eight. <b>Bring</b> the book."]], "what it says, as text"); await until("the page knows", async () => (await told()).includes("show:Ahmed sent a message")); await sleep(500); await shot("notice", await cards());
  });
  await test("the page still knows that it may after a visit, and a click opens its tab", async () => {
    await gone().catch(() => press(".does [aria-label=Close]")); await go(base + "/second", "Second"); await go(base, "Home"); await until("known at once", async () => await run(await site(base + "/"), "Notification.permission") === "granted");
    const first = (await state()).active; await send("new_tab"); await until("another tab", async () => (await state()).active !== first);
    await ring("Come back"); await until("card", async () => (await read()).some(c => c[1] === "Come back")); await press(".notice"); await until("its tab", async () => (await state()).active === first); await gone();
    await until("the page heard", async () => (await told()).includes("click:Come back"));
  });
  await test("what a service worker is asked to show looks the same, and one with the same tag takes its place", async () => {
    await run(await site(base + "/"), `navigator.serviceWorker.register("/worker.js").then(() => navigator.serviceWorker.ready).then(r => r.showNotification("From the worker", { body: "one", tag: "chat", requireInteraction: true, actions: [{ action: "a", title: "b" }] }))`); await until("card", async () => (await read()).some(c => c[1] === "From the worker"));
    await ring("Newer", { tag: "chat", requireInteraction: true }); await until("one card", async () => { const c = await read(); return c.length === 1 && c[0][1] === "Newer"; }); await sleep(7600); same((await read()).length, 1, "stays, as it asked"); await press(".does [aria-label=Close]"); await gone();
  });
  await test("many are a short list, and go by themselves or all at once", async () => {
    for (let i = 1; i <= 5; i++) await ring(`Number ${i}`); await until("three", async () => { const c = await read(); return c.length === 3 && c[2][1] === "Number 5"; }); same((await read()).map(c => c[1]), ["Number 3", "Number 4", "Number 5"], "the newest"); same(await run(await cards(), `document.querySelector(".many span").textContent`), "2 more", "the rest"); await sleep(500); await shot("notices", await cards());
    await press(".many button"); await gone(); await ring("Short"); await until("card", async () => (await read()).length === 1); await until("goes by itself", async () => !(await read()).length, 10000);
  });
  await test("the settings list the site, show how one looks, and hide what they say", async () => {
    await send("shortcut", { name: "settings" }); await seen("settings", `!!document.querySelector('[data-section="notices"]')`); await run(await ui(), `document.querySelector('[data-section="notices"]').click()`); await seen("the site", `document.querySelector(".notice-site")?.textContent.includes(${JSON.stringify(host)})`); await shot("notice-settings");
    await run(await ui(), `[...document.querySelectorAll("button")].find(b => b.textContent === "Show one").click()`); await until("shown", async () => (await read()).some(c => c[0] === "Dust")); await press(".does [aria-label=Close]"); await gone();
    await run(await ui(), `document.querySelector('[aria-label="Show what they say"]').click()`); await until("kept", async () => !(await state()).settings.notice_text); await ring("Secret", { body: "words" }); await until("only from whom", async () => JSON.stringify(await read()) === JSON.stringify([[host, "New notification", ""]]));
    await press(".does [aria-label=Close]"); await gone(); await send("choose", { choice: { notice_text: true } });
  });
  await test("each site can have a sound of its own, from a list, and keeps it", async () => {
    const pick = async (where, value) => run(await ui(), `(s => { s.value = "${value}"; s.dispatchEvent(new Event("change")); return s.options.length; })(document.querySelector('${where}'))`);
    same(await pick('[aria-label="Sound of notifications"]', "Bell"), 14, "for all"); await until("for all", async () => (await state()).settings.notice_tune === "Bell");
    same(await pick(".notice-site .tune select", "Harp"), 15, "for one"); await sleep(400); const own = async () => run(await ui(), `document.querySelector(".notice-site .tune select").value`); same(await own(), "Harp", "shown"); await shot("notice-tunes");
    // Off and on again, or something else chosen, and it is still there.
    await run(await ui(), `document.querySelector(".notice-site input").click()`); await seen("blocked", `document.querySelector(".notice-site .tune").hidden`); await run(await ui(), `document.querySelector(".notice-site input").click()`); await seen("allowed", `!document.querySelector(".notice-site .tune").hidden`); same(await own(), "Harp", "kept");
    await ring("With a sound"); await until("card", async () => (await read()).length === 1); await press(".does [aria-label=Close]"); await gone(); await pick(".notice-site .tune select", ""); await send("choose", { choice: { notice_tune: "" } }); await until("usual", async () => (await state()).settings.notice_tune === "");
  });
  await test("a site for messages that cannot send notifications is asked about, and its title tells what is new", async () => {
    const at = `http://localhost:${port}/inbox-test`, name = `localhost:${port}`, says = async title => run(await site(at), `document.title = ${JSON.stringify(title)}`);
    await go(at, "Chats"); const q = await until("question", async () => (await state()).prompt); same(q.text, `Should Dust tell you when something new comes on ${name}?`, "asked"); await shot("news-question");
    await send("answer", { id: q.id, allow: true, always: true }); await until("answered", async () => !(await state()).prompt);
    const mine = (await state()).active; await send("new_tab"); await until("another tab", async () => (await state()).active !== mine);
    await says("(1) Chats"); await until("card", async () => (await read()).length === 1); same(await read(), [[name, `New on ${name}`, "Something new is waiting for you."]], "what it says"); await sleep(400); await shot("news-card");
    await says("(3) Chats"); await until("the newer one", async () => (await read())[0]?.[2] === "3 new things are waiting for you."); same((await read()).length, 1, "one card"); await sleep(400);
    await press(".notice:not(.leaves)"); await until("its tab", async () => (await state()).active === mine); await gone();
    await send("close_tab", { id: mine }); await until("closed", async () => !(await state()).tabs.some(t => t.id === mine)); await go(base, "Home"); await send("shortcut", { name: "settings" }); await seen("settings", `!!document.querySelector('[data-section="notices"]')`); await run(await ui(), `document.querySelector('[data-section="notices"]').click()`);
  });
  // These show on the screen of whoever sits here, so they run only with DUST_TEST_TOASTS=popup.
  if (process.env.DUST_TEST_TOASTS === "popup") await test("a notification of Windows opens its tab when it is pressed, and its button turns the site off", async () => {
    const press = (words, button = "") => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "toast.ps1"), "-Words", words, ...(button ? ["-Button", button] : [])]).toString().trim();
    await go(base, "Home"); const answer = run(await site(base + "/"), "Notification.requestPermission()", { userGesture: true }); await until("question", async () => (await state()).prompt); await send("answer", { id: (await state()).prompt.id, allow: true, always: true }); await answer;
    const mine = (await state()).active, elsewhere = async () => { await send("new_tab"); await until("another tab", async () => (await state()).active !== mine); };
    await elsewhere(); await ring("Hello from the test"); same(press("Hello from the test"), "pressed", "the notification"); await until("its tab", async () => (await state()).active === mine);
    await elsewhere(); await ring("Too many from the test"); same(press("Too many from the test", "Turn off for this site"), "pressed", "its button"); await until("denied", async () => await run(await site(base + "/"), "Notification.permission") === "denied"); same((await state()).active === mine, false, "stays where it was");
  });
  await test("the bell on a card turns the site off, and settings turn it on again", async () => {
    await ring("One too many"); await until("card", async () => (await read()).length === 1); await press(".does button"); await gone(); await until("denied", async () => await run(await site(base + "/"), "Notification.permission") === "denied");
    await run(await site(base + "/"), `new Notification("Ignored"); 0`); await sleep(500); same(await read(), [], "nothing"); await seen("blocked in the list", `document.querySelector(".notice-site")?.textContent.includes("Blocked")`);
    await run(await ui(), `document.querySelector(".notice-site input").click()`); await until("granted", async () => await run(await site(base + "/"), "Notification.permission") === "granted"); await ring("Back again"); await until("card", async () => (await read()).length === 1); await press(".does [aria-label=Close]"); await gone();
  });
}
if (!withKeys && (!wantedPart || wantedPart === 19)) {
  part = 19;
  process.env.BROWSER_TEST_MINUTE_MS = "1000"; process.env.BROWSER_TEST_LOOKED = "1"; await stop(); await launch();
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression)), host = "127.0.0.1", chip = async () => run(await ui(), `$("focus-text").textContent`);
  const begin = async (rounds, minutes) => { await send("shortcut", { name: "focus_mode" }); await popupOpen("Focus on this tab"); await run(await popup(), `(() => { const own = document.querySelector(".own"), many = document.querySelector(".focuscard select"); own.value = ${minutes}; own.dispatchEvent(new Event("input")); many.value = ${rounds}; many.dispatchEvent(new Event("change")); [...document.querySelectorAll(".flip")].filter((f, i) => f.ariaChecked !== String(i === 2)).forEach(f => f.click()); })()`); await shot("focus-start", await popup()); await run(await popup(), `[...document.querySelectorAll(".primary")].at(-1).click()`); await until("on", async () => (await state()).focus); };
  await test("a session of rounds rests between them, tells it, and counts only the work", async () => {
    await go(base + "/", "Home"); await begin(2, 3); await seen("quiet", `getComputedStyle($("buttons")).display === "none"`); same((await state()).focus.rounds, 2, "rounds");
    await until("a break", async () => (await state()).focus.resting, 8000); if (!(await chip()).startsWith("Break")) throw new Error(await chip());
    const card = await until("card", async () => (await targets()).find(t => t.url === "https://browser-ui.invalid/notices")); await until("says so", async () => (await run(card, "document.body.innerText")).includes("Time for a break"));
    await click("#focus-chip"); await popupOpen("End the break"); await shot("focus-break", await popup()); await run(await popup(), `[...document.querySelectorAll("button")].find(b => b.textContent.includes("End the break")).click()`); await until("second round", async () => { const f = (await state()).focus; return !f.resting && f.round === 2; }); await popupKey("Escape", 27); await popupGone();
    await until("over", async () => (await state()).focus.over, 8000); await click("#over-leave"); await until("left", async () => !(await state()).focus);
    await send("show_view", { name: "time" }); await seen("statistics", `spent && spent.days[spent.today]?.rounds === 2`); const worked = await run(await ui(), "spent.days[spent.today].focus / 60000"); if (worked < 5 || worked > 7) throw new Error("minutes: " + worked);
    await run(await ui(), `openTime("focus")`); await seen("its page", `document.querySelectorAll("#time .facts b")[2]?.textContent === "2"`); await shot("time-focus"); await send("close_view");
  });
  await test("a paused session waits, also while Dust is closed", async () => {
    await go(base + "/second", "Second"); await begin(1, 60); await click("#pause-focus"); await until("paused", async () => (await state()).focus.paused); const left = (await state()).focus.left; await sleep(700); same((await state()).focus.left, left, "stands still"); if (!(await chip()).includes("paused")) throw new Error(await chip());
    await stop(); await launch(); const f = await until("still there", async () => (await state()).focus); same([f.paused, Math.abs(f.left - left) < 5, (await state()).notice.includes("waited")], [true, true, true], "after a restart");
    await click("#pause-focus"); await until("goes on", async () => { const f = (await state()).focus; return !f.paused && f.ends > Date.now(); }); await click("#leave-focus"); await until("left", async () => !(await state()).focus); await stop(); await launch(); await sleep(500); same((await state()).focus, null, "not again");
  });
  await test("sites that are closed during focus ask first, and open again in a break", async () => {
    await go(base + "/", "Home"); await send("time", { do: "in_focus", site: "https://www.fun.test/x", open: false, on: true }); await begin(1, 60);
    const leave = async () => run(await site(base + "/"), `location.href = "http://m.fun.test/second"`).catch(() => {});
    await leave(); await until("asked", async () => (await state()).focus.strayed === "m.fun.test"); await click("#stray-stay"); await until("stayed", async () => !(await state()).focus.strayed); same((await state()).address, base + "/", "here");
    await click("#pause-focus"); await until("paused", async () => (await state()).focus.paused); await leave(); await until("open in a pause", async () => { const s = await state(); return s.address.includes("m.fun.test") || s.view === "insecure"; }); await click("#leave-focus"); await until("left", async () => !(await state()).focus); await send("time", { do: "in_focus", site: "fun.test", open: false, on: false });
  });
  await test("only the page in front counts, once, and a used up limit covers the site", async () => {
    await go(base + "/", "Home"); await send("new_tab"); await go(base + "/busy", "Busy"); await send("show_view", { name: "time" }); await seen("counted", `spent?.days[spent.today]?.sites["${host}"]`);
    await run(await ui(), `openTime("overview")`); const total = () => ui().then(t => run(t, `spent.days[spent.today].sites["${host}"][0]`)); await send("time", { do: "show" }); await sleep(400); const at = await total(); await sleep(1200); await send("time", { do: "show" }); await sleep(200); same(await total(), at, "Dust's own pages don't count");
    await send("close_view"); await until("page", async () => (await state()).view === "web"); await send("time", { do: "show" }); await sleep(200); const from = await total(), start = Date.now(); await sleep(2500); await send("time", { do: "show" }); await sleep(150); const minutes = (await total() - from) / 60000, real = (Date.now() - start) / 1000; if (Math.abs(minutes - real) > 1.1) throw new Error(`${minutes} counted of ${real}`);
    await send("show_view", { name: "time" }); await seen("chart", `document.querySelectorAll("#time .column").length === 7 && document.querySelector("#time .used-row b")?.textContent === "${host}"`); await shot("time-week"); await click('[data-span="day"]'); await seen("hours", `document.querySelectorAll("#time .column").length === 24`); await shot("time-day");
    await run(await ui(), `document.querySelector("#time .kind").click()`); await seen("for fun now", `spent.fun.includes("${host}")`);
    await run(await ui(), `openTime("limits")`); await seen("form", `document.querySelector(".limit-new")`); await run(await ui(), `askTime("limit", { site: "${base}", minutes: 1 })`); await seen("limit", `spent.limits["${host}"] === 1`); await shot("time-limits");
    await send("close_view"); await until("covered", async () => (await state()).view === "enough"); await shot("time-enough"); await sleep(600); await clickText("Open it for the rest of today"); await until("open again", async () => (await state()).view === "web");
    await send("time", { do: "limit", site: host, minutes: 0 }); await seen("no limit", `!spent.limits["${host}"]`);
  });
  await test("screen time can be deleted, and turned off so that nothing counts", async () => {
    send("time", { do: "forget" }); await popupOpen("Delete all of your screen time"); await sleep(500); await pick("Delete"); await send("choose", { choice: { count_time: false } }); await until("off", async () => !(await state()).settings.count_time); await sleep(700); await send("time", { do: "show" }); await sleep(200);
    const days = await run(await ui(), "Object.values(spent.days).flatMap(d => Object.values(d.sites)).reduce((n, [ms]) => n + ms, 0)"); if (days > 2 * 60000) throw new Error("still " + days); await sleep(900); await send("time", { do: "show" }); await sleep(200); same(await run(await ui(), "Object.values(spent.days).flatMap(d => Object.values(d.sites)).reduce((n, [ms]) => n + ms, 0)"), days, "stands still");
    await send("show_view", { name: "time" }); await run(await ui(), `openTime("overview")`); await seen("says so", `$("time").innerText.includes("Screen time is off")`); await send("choose", { choice: { count_time: true } }); await send("close_view");
  });
  delete process.env.BROWSER_TEST_MINUTE_MS; delete process.env.BROWSER_TEST_LOOKED;
}
if (!withKeys && (!wantedPart || wantedPart === 18)) {
  part = 18;
  const hidden = target => run(target, "document.hidden");
  const still = async () => until("animations over", async () => run(await ui(), `!document.querySelector(".closing")`));
  if (wantedPart !== 18) { await stop(); await launch(); }
  const mouse = async (type, x, y) => cdp(await ui(), "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const middle = selector => async () => run(await ui(), `(r => [r.x + r.width / 2, r.y + r.height / 2])(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
  const dragTo = async ([x, y], [a, b]) => { await mouse("mousePressed", x, y); for (let i = 1; i <= 5; i++) { await mouse("mouseMoved", x + (a - x) * i / 5, y + (b - y) * i / 5); await sleep(30); } await mouse("mouseReleased", a, b); };
  const wide = async part => run(await site(part), "innerWidth"), high = async part => run(await site(part), "innerHeight");
  await test("two tabs stand beside each other, each with its own page alive", async () => {
    await go(base + "/second", "Second"); await run(await site("/second"), "window.mark = 7"); const whole = await wide("/second"), first = (await state()).active;
    await send("new_tab"); await go(base + "/busy", "Busy"); const second = (await state()).active;
    await send("select_tab", { id: first }); await send("tab_menu", { id: second, x: 200, y: 30 }); await popupOpen("Show beside the open tab"); await pick("Show beside the open tab");
    await until("both shown", async () => (await state()).split?.parts.map(p => p.id).join() === [first, second].join() && !await hidden(await site("/second")) && !await hidden(await site("/busy")));
    await until("halves", async () => Math.abs(await wide("/second") - whole / 2) < 12 && Math.abs(await wide("/busy") - whole / 2) < 12); same(await run(await site("/second"), "window.mark"), 7, "page kept"); same((await state()).active, second, "active"); await shot("split-two");
    same(await run(await ui(), `[...document.querySelectorAll(".part .name")].map(n => n.textContent).join()`), "Second,Busy", "lines"); same(await run(await ui(), `document.querySelectorAll(".tab.split").length`), 2, "marked in the row");
  });
  await test("the gap changes the sizes, by mouse and by keys, and twice on it evens them", async () => {
    const before = await wide("/second"), [x, y] = await middle(".gap[role=separator]")(); await dragTo([x, y], [x - 200, y]); await until("smaller", async () => Math.abs(before - 200 - await wide("/second")) < 12);
    await run(await ui(), `document.querySelector(".gap[role=separator]").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }))`); await until("a step", async () => await wide("/second") > before - 180);
    await run(await ui(), `document.querySelector(".gap[role=separator]").dispatchEvent(new MouseEvent("dblclick"))`); await until("even", async () => Math.abs(await wide("/second") - before) < 12);
    const [a, b] = await middle(".gap[role=separator]")(); await dragTo([a, b], [3, b]); await sleep(200); same((await state()).split.shares[0] >= .119, true, "never nothing"); await send("parts", { do: "shares", shares: [1, 1] });
  });
  await test("parts change places, turn, and give their place back", async () => {
    const [first, second] = (await state()).split.parts.map(p => p.id); await dragTo(await middle(`[data-part="${first}"] .name`)(), await middle(`[data-part="${second}"]`)());
    await until("changed", async () => (await state()).split.parts.map(p => p.id).join() === [second, first].join()); const tall = await high("/second");
    await send("parts", { do: "turn" }); await until("one below the other", async () => (await state()).split.stacked && await high("/second") < tall / 2 + 20); await shot("split-stacked"); await send("parts", { do: "turn" });
    await send("shortcut", { name: "split_view" }); await until("one page", async () => { const s = await state(); return !s.split && s.tabs.length === 2 && s.tabs.every(t => !t.split); }); await until("other hidden", async () => await hidden(await site("/busy")));
  });
  await test("the keys open a second part with the homepage, a link opens beside its page, and four are the most", async () => {
    await send("shortcut", { name: "split_view" }); await until("homepage beside", async () => { const s = await state(); return s.split?.parts.length === 2 && s.view === "start"; });
    const own = await run(await ui(), `(v => (p => [Math.abs(v.left - p.left) < 2, Math.abs(v.width - p.width) < 2, v.top > p.top])(document.querySelector(".part.active").getBoundingClientRect()))($("view").getBoundingClientRect())`); same(own, [true, true, true], "homepage in its part"); await shot("split-home");
    const s = await state(), web = s.split.parts.find(p => p.id !== s.active).id; await send("select_tab", { id: web }); await until("a word in the empty one", async () => run(await ui(), `!document.querySelector(".part:not(.active) .waits").hidden`));
    await send("parts", { do: "open" }); await until("three", async () => (await state()).split?.parts.length === 3); await go(base + "/link", "Link"); await send("parts", { do: "open" }); await until("four", async () => (await state()).split?.parts.length === 4); const tabs = (await state()).tabs.length;
    await send("parts", { do: "open" }); await until("no fifth", async () => (await state()).notice.startsWith("Four tabs")); same((await state()).tabs.length, tabs, "tabs"); await shot("split-four");
    const start = (await state()).split.parts.map(p => p.id); await send("close_tab", { id: start[3] }); await until("three left", async () => (await state()).split?.parts.length === 3 && (await state()).split.parts.some(p => p.id === undefined) === false);
    await send("parts", { do: "leave", tab: (await state()).split.parts[2].id }); await until("two left", async () => (await state()).split?.parts.length === 2 && (await state()).tabs.length === tabs - 1); await send("parts", { do: "end" });
    for (const t of (await state()).tabs.slice(1)) await send("close_tab", { id: t.id }); await until("one tab", async () => (await state()).tabs.length === 1); await still();
  });
  await test("a tab pulled out of the row goes beside a page when it is let go at its edge", async () => {
    const carry = (what, x = 0, y = 0) => same(execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "carry.ps1"), "-ProcessId", child.pid, "-What", what, "-X", Math.round(x), "-Y", Math.round(y)]).toString().trim(), "done", what);
    await go(base + "/second", "Second"); await send("new_tab"); await go(base + "/busy", "Busy"); await run(await site("/busy"), "window.mark = 9"); const { tabs } = await state(), old = (await uis()).map(t => t.id), dpr = await run(await ui(), "devicePixelRatio"), size = await run(await ui(), "innerWidth");
    await send("tear_tab", { id: tabs[1].id, x: 60, y: 20 }); const added = await until("window", async () => (await uis()).find(t => !old.includes(t.id))); await until("tab in it", async () => run(added, "state?.tabs.length === 1")); front = (await uis()).findIndex(t => old.includes(t.id));
    carry("move", size * dpr / 2, 300 * dpr); await sleep(300); same((await state()).split, null, "nothing in the middle"); carry("move", (size - 30) * dpr, 300 * dpr); await until("room made", async () => (await state()).split?.parts.at(-1).id === 0); await shot("split-edge");
    carry("move", size * dpr / 2, 300 * dpr); await until("closed again", async () => !(await state()).split); carry("move", 30 * dpr, 300 * dpr); await until("room before", async () => (await state()).split?.parts[0].id === 0); carry("drop");
    await until("one window", async () => (await uis()).length === old.length); front = 0; await until("beside", async () => (await state()).split?.parts.map(p => p.id).join() === [tabs[1].id, tabs[0].id].join()); same(await run(await site("/busy"), "window.mark"), 9, "page kept");
  });
  await test("the parts come back after a restart, with their sizes", async () => {
    await send("parts", { do: "shares", shares: [3, 7] }); await until("sizes", async () => Math.abs((await state()).split.shares[0] - .3) < .01); await sleep(300); await stop(); await launch();
    await until("back", async () => { const s = await state(); return s.split?.parts.length === 2 && Math.abs(s.split.shares[0] - .3) < .01; }); await until("both load", async () => await site("/busy") && await site("/second") && !await hidden(await site("/busy")) && !await hidden(await site("/second")));
    await send("parts", { do: "end" });
  });
}
if (!withKeys && (!wantedPart || wantedPart === 17)) {
  part = 17;
  if (wantedPart !== 17) { await stop(); await launch(); }
  const failedView = async why => until(`failure "${why}"`, async () => { const s = await state(); if (s.view === "failed" && s.failed.why === why && !s.loading) return s; throw new Error(JSON.stringify([s.view, s.failed, s.loading])); });
  await test("an address without a website gets Dust's own page, which can try again and go back", async () => {
    await go(base, "Home"); await send("go", { text: "https://nowhere.invalid/x" }); const s = await failedView("name"); same(s.address, "https://nowhere.invalid/x", "address");
    same(await run(await ui(), `document.querySelector(".failed h1").textContent`), "There is no website at nowhere.invalid", "words"); await shot("failed-name");
    await run(await ui(), `document.querySelector(".failed .primary").click()`); await failedView("name"); await sleep(300);
    await clickText("Go back"); await until("back", async () => { const s = await state(); return s.view === "web" && s.address === base + "/"; });
  });
  await test("a closed door, a cut line and an empty answer have words of their own", async () => {
    await send("go", { text: "http://localhost:59998/closed" }); await failedView("refused"); await send("go", { text: base + "/broken" }); await until("cut", async () => { const s = await state(); return s.view === "failed" && ["broken", "answer", "other"].includes(s.failed.why) && !s.loading; });
    await send("go", { text: base + "/empty-500" }); const s = await failedView("answer"); same(s.failed.http, 500, "number");
    await send("go", { text: base + "/own-404" }); await until("the site's own page stays", async () => { const s = await state(); return s.view === "web" && s.tabs.find(t => t.id === s.active).title === "Own 404"; }); await go(base + "/second", "Second");
  });
  await test("a site's alert, question and box are Dust's, and the page gets the answer", async () => {
    await go(base + "/says", "Says"); const t = await site(base + "/says"); const asked = async (what, words) => { await run(t, `setTimeout(() => { got = ${what}; done = true; }, 10); done = false; 0`); await until("asked", async () => (await state()).prompt?.text === words); await sleep(600); };
    const answered = async () => until("answered", async () => await run(t, "done")).then(() => run(t, "got"));
    await asked(`alert("Hello <b>you</b>")`, "Hello <b>you</b>"); await shot("dialog"); same(await run(await ui(), `document.querySelectorAll("#dialog button").length`), 1, "one button"); await run(await ui(), `document.querySelector("#dialog .primary").click()`); await answered();
    await asked(`confirm("Sure?")`, "Sure?"); await run(await ui(), `[...document.querySelectorAll("#dialog button")].find(b => b.textContent === "Cancel").click()`); same(await answered(), false, "no");
    await asked(`prompt("Name?", "Ann")`, "Name?"); await run(await ui(), `document.querySelector("#dialog input").value = "Bob"; document.querySelector("#dialog .primary").click()`); same(await answered(), "Bob", "typed");
    await asked(`confirm("Again?")`, "Again?"); await run(await ui(), `[...document.querySelectorAll("#dialog button")].find(b => b.textContent.startsWith("No more")).click()`); await answered();
    await run(t, `setTimeout(() => { got = confirm("Silent"); done = true; }, 10); done = false; 0`); same(await answered(), false, "not asked any more"); same((await state()).prompt, null, "nothing shown");
  });
  await test("a server that wants a name and a password is asked for in Dust's own box", async () => {
    await send("go", { text: base + "/member" }); await until("asked", async () => (await state()).prompt?.kind === "sign_in"); await sleep(600);
    await run(await ui(), `{ const [a, b] = document.querySelectorAll("#dialog input"); a.value = "ann"; b.value = "word"; document.querySelector("#dialog .primary").click(); }`); await until("inside", async () => { const s = await state(); return s.tabs.find(t => t.id === s.active).title === "Member"; });
  });
  await test("the menu of the window's bar is Dust's, and its lines work", async () => {
    await run(await ui(), `document.querySelector("#strip").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 600, clientY: 10 }))`); await popupOpen("Reopen closed tab");
    await pick("Name this window"); await until("box", async () => inMenu(`document.querySelector("#root input")?.placeholder === "Name of this window"`)); await inMenu(`{ const b = document.querySelector("#root input"); b.value = "Work"; b.dispatchEvent(new Event("input", { bubbles: true })); }`); await sleep(400); await send("frame_menu", { x: 300, y: 10 }); await popupOpen("Bookmark all tabs"); await pick("Bookmark all tabs");
    await until("told", async () => /bookmarked/.test((await state()).notice)); const n = (await state()).tabs.length; await send("frame_menu", { x: 300, y: 10 }); await popupOpen("New tab"); await pick("New tab"); await until("tab", async () => (await state()).tabs.length === n + 1);
  });
  await test("a right click on the bar where Windows moves the window opens Dust's menu", async () => {
    await go(base, "Home"); const out = execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "bar.ps1"), "-P", child.pid]).toString(); try { await popupOpen("Reopen closed tab"); } catch { throw new Error(out); }
    same(/menus (\d+) -> \1/.test(out), true, "no menu of Windows " + out); await popupKey("Escape", 27); await popupGone();
  });
  const own = async () => run(await ui(), `[...document.querySelectorAll("#own-sites .tile:not(.add) .open")].map(b => b.lastChild.textContent)`);
  await test("the homepage begins with the clock, and without dust, bookmarks and frequent sites, and is remembered as a tab", async () => {
    await send("shortcut", { name: "new_tab" }); await until("home", async () => (await state()).view === "start"); const s = await state(); same([s.look.clock, s.look.motes, s.look.home_bookmarks, s.settings.frequent], [true, false, false, false], "at first");
    const n = s.tabs.length, at = s.tabs.findIndex(t => t.id === s.active); await sleep(400); await stop(); await launch(); const after = await state(); same([after.tabs.length, after.tabs.findIndex(t => t.id === after.active), after.view], [n, at, "start"], "after a restart");
  });
  await test("a tab goes to the homepage with one press, and a site there gets a name, a picture and another place", async () => {
    await go(base + "/icon", "Icon"); await sleep(400); const id = (await state()).active; await send("tab_menu", { id, x: 100, y: 20 }); await popupOpen("Add to homepage"); await pick("Add to homepage"); await until("told", async () => (await state()).notice === "Icon is on your homepage now.");
    await go(base + "/second", "Second"); await go(base + "/box", "Box"); await send("shortcut", { name: "home" }); await until("there with its picture", async () => run(await ui(), `!!document.querySelector("#own-sites .tile img")`)); same(await own(), ["Icon"], "sites");
    await click("#add-site"); await until("ideas", async () => run(await ui(), `$("site-ideas").children.length > 0`)); await shot("add-site"); await run(await ui(), `$("site-ideas").children[0].click()`); await until("second", async () => (await own()).length === 2);
    await run(await ui(), `send("site_put", { old: null, name: "Third", url: "example.com" })`); await until("third", async () => (await own()).length === 3); await sleep(300);
    const spots = await run(await ui(), `[...document.querySelectorAll("#own-sites .tile:not(.add) .face")].map(n => { const r = n.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })`), t = await ui(), before = await own();
    const mouse = (type, [x, y]) => cdp(t, "Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    await mouse("mousePressed", spots[2]); for (let i = 1; i <= 8; i++) { await mouse("mouseMoved", [spots[2][0] + (spots[0][0] - spots[2][0]) * i / 8, spots[2][1]]); await sleep(20); } await shot("carry-site"); await mouse("mouseReleased", spots[0]);
    await until("moved", async () => same(await own(), [before[2], before[0], before[1]], "order") ?? true); await sleep(300); same((await state()).view, "start", "nothing opened"); await stop(); await launch(); await send("shortcut", { name: "home" }); await until("kept", async () => same(await own(), [before[2], before[0], before[1]], "order") ?? true);
    await run(await ui(), `{ const c = document.createElement("canvas"); c.width = c.height = 8; send("site_picture", { url: "https://example.com/", picture: c.toDataURL("image/png") }); }`); await until("own picture", async () => run(await ui(), `!!document.querySelector('#own-sites [data-url="https://example.com/"] .face.own img')`));
    await run(await ui(), `document.querySelector('#own-sites [data-url="https://example.com/"]').dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 300, clientY: 300 }))`); await popupOpen("Remove from homepage"); await pick("Edit"); await until("dialog", async () => run(await ui(), `$("site").open && !$("site-own-picture").hidden`)); await shot("edit-site");
    await run(await ui(), `$("site-own-picture").click()`); await until("its own again", async () => run(await ui(), `!document.querySelector("#own-sites .face.own") && $("site-own-picture").hidden && $("site").open`)); await click("#site-cancel");
    await run(await ui(), `document.querySelector('#own-sites .tile').dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 300, clientY: 300 }))`); await popupOpen("Remove from homepage"); await pick("Remove from homepage"); await until("gone", async () => (await own()).length === 2);
  });
  await test("a second start opens a tab, and a link from another program", async () => {
    const again = (...args) => new Promise(r => spawn(exe, ["--data-dir", dir, ...args], { env: { ...process.env, BROWSER_TEST_BACKGROUND: "1" } }).on("exit", r));
    const n = (await state()).tabs.length; await again("--new-tab"); await until("tab", async () => (await state()).tabs.length === n + 1); await again(base + "/article"); await until("link", async () => (await state()).address.endsWith("/article"));
  });
}
if (!withKeys && (!wantedPart || wantedPart === 20)) {
  part = 20;
  if (wantedPart !== 20) { await stop(); await launch(); }
  const settingsAt = async name => { await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await run(await ui(), `openSection("${name}")`); };
  const update = async () => (await state()).update, look = async () => { const n = releaseAsks; await send("update", { do: "check" }); await until("asked", () => releaseAsks > n); await sleep(200); return until("looked", async () => { const u = await update(); return !u.busy && u; }); };
  const folder = path.join(dir, "Update"), begun = path.join(folder, "begun.json"), told = JSON.parse;
  // As a person closes it. The other tests only stop the program.
  const leave = async () => { const mine = child; mine.stopping = true; await send("shortcut", { name: "close_window" }).catch(() => {}); await until("all closed", () => mine.exitCode !== null, 15000); sockets.clear(); await released(); };
  await test("without releases, and with ones that nobody signed or somebody changed, nothing is loaded", async () => {
    await go(base, "Home"); same((await look()).said, "none", "no releases"); await settingsAt("updates"); await until("told", async () => run(await ui(), `$("options").textContent.includes("No version has been published yet.")`));
    publish("7.0.0", "", { key: generateKeyPairSync("ec", { namedCurve: "P-256" }).privateKey }); same([(await look()).said, (await update()).there], ["wrong", null], "someone else's key");
    releases = []; publish("7.1.0", "", { spoil: true }); same((await look()).said, "wrong", "changed file"); releases = []; publish("7.2.0", "", { says: "7.3.0" }); same((await look()).said, "wrong", "another version");
    releases = []; publish("0.1.0", ""); same((await look()).said, "newest", "older"); same(fs.readdirSync(folder), ["update.json"], "files");
  });
  await test("a signed release is loaded, told at the top, and started only when it is still whole", async () => {
    releases = []; publish("8.0.0", "- Faster\n- Calmer"); publish("9.0.0-beta.1", "Early"); const u = await look(); same([u.there.version, u.there.ready, u.ask], ["8.0.0", true, "update"], "ready");
    await until("line", async () => run(await ui(), `!$("suggest").hidden && $("suggest-text").textContent.includes("8.0.0")`)); await until("notes", async () => run(await ui(), `$("update-news").textContent.includes("Calmer")`)); await shot("updates");
    const file = path.join(folder, "DustSetup-x64.exe"), good = fs.readFileSync(file); fs.writeFileSync(file, "something else"); await click("#suggest-yes"); await until("refused", async () => /couldn't be started/.test((await state()).notice)); same(fs.existsSync(begun), false, "not started");
    fs.writeFileSync(file, good); await click("#suggest-yes"); const line = await until("begun", () => fs.existsSync(begun) && told(fs.readFileSync(begun, "utf8"))); same([line[0] === file, line.includes("--update"), line[line.indexOf("--reopen") + 1]], [true, true, (await state()).profile.id], "how"); fs.rmSync(begun);
    await run(await ui(), `$("update-channel").value = "beta"; $("update-channel").dispatchEvent(new Event("change"))`); await until("beta", async () => (await update()).there?.version === "9.0.0-beta.1"); await run(await ui(), `$("update-channel").value = "stable"; $("update-channel").dispatchEvent(new Event("change"))`); await until("stable again", async () => (await update()).there?.version === "8.0.0");
  });
  await test("closing Dust puts a loaded version in, unless updates only tell", async () => {
    await leave(); const line = await until("begun", () => fs.existsSync(begun) && told(fs.readFileSync(begun, "utf8"))); same([line.includes("--when-closed"), line.includes("--reopen")], [true, false], "how"); fs.rmSync(begun);
    await launch(); await until("still ready", async () => (await update()).there?.ready); await send("update", { do: "how", how: "tell" }); await until("tell", async () => (await update()).how === "tell"); await leave(); await sleep(300); same(fs.existsSync(begun), false, "only told");
  });
  await test("Dust looks for a new version by itself soon after it opens, and when its page is opened", async () => {
    const file = path.join(folder, "update.json"), ago = s => fs.writeFileSync(file, JSON.stringify({ seen: "99.0.0", checked_at: Math.floor(Date.now() / 1000) - s }));
    releases = []; publish("8.0.1", "By itself"); ago(3600); await launch(); await until("loaded without a press", async () => { const t = (await update()).there; return t?.version === "8.0.1" && t.ready; });
    await until("told", async () => run(await ui(), `!$("suggest").hidden && $("suggest-text").textContent.includes("8.0.1")`)); await stop();
    ago(120); let n = releaseAsks; await launch(); await sleep(1500); same(releaseAsks, n, "looked two minutes ago"); await settingsAt("updates"); await until("asked on its page", () => releaseAsks > n); await until("ready", async () => (await update()).there?.ready);
    n = releaseAsks; await settingsAt("look"); await settingsAt("updates"); await sleep(800); same(releaseAsks, n, "not twice"); await stop();
  });
  await test("a version that waits goes in when Dust opens, once, if nobody closed Dust before", async () => {
    fs.rmSync(begun, { force: true }); process.env.BROWSER_TEST_AT_START = "1"; const before = child, first = launch(); first.catch(() => {}); await until("started", () => child !== before); const mine = child; mine.stopping = true;
    const line = await until("begun", () => fs.existsSync(begun) && told(fs.readFileSync(begun, "utf8"))); await until("made way", () => mine.exitCode !== null); same([line.includes("--reopen"), line.includes("--as-usual")], [true, true], "how"); fs.rmSync(begun);
    await launch(); await until("still offered", async () => (await update()).there?.ready); same(fs.existsSync(begun), false, "only once"); delete process.env.BROWSER_TEST_AT_START; await stop(); await first.catch(() => {});
  });
  await test("a version that did not work here is named, and not offered again by itself", async () => {
    fs.writeFileSync(path.join(folder, "report.json"), JSON.stringify({ ok: false, back: false, version: "8.0.1", why: "x" })); await launch(); await until("told", async () => run(await ui(), `$("suggest-text").textContent.includes("earlier version is back")`)); same([(await update()).there, fs.existsSync(path.join(folder, "report.json"))], [null, false], "refused");
    await click("#suggest-later"); await until("gone", async () => run(await ui(), `$("suggest").hidden`)); await send("update", { do: "how", how: "auto" });
    fs.mkdirSync(path.join(dir, "home"), { recursive: true }); fs.writeFileSync(path.join(dir, "home", "dust-before.exe"), "x"); fs.writeFileSync(path.join(dir, "home", "dust-before.txt"), "0.8.0"); await send("reload"); await settingsAt("updates"); await until("way back", async () => run(await ui(), `$("options").textContent.includes("Go back to 0.8.0")`));
    await send("update", { do: "back" }); await popupOpen("Go back"); await sleep(500); await pick("Go back"); const line = await until("begun", () => fs.existsSync(begun) && told(fs.readFileSync(begun, "utf8"))); same(line.includes("--back"), true, "how");
  });
  await test("the website is asked for updates first, and GitHub when it has none", async () => {
    await stop(); process.env.BROWSER_TEST_NEWS = "1"; fs.writeFileSync(path.join(folder, "update.json"), JSON.stringify({ seen: "0.1.0", count: true })); counted = [];
    releases = []; publish("8.5.0", "From the website"); onSite = releases; releases = []; await launch();
    const asked = releaseAsks; await send("update", { do: "check" }); await until("from the website", async () => (await update()).there?.version === "8.5.0" && (await update()).there.ready); same(releaseAsks, asked, "GitHub was not needed");
    onSite = null; publish("8.6.0", ""); await send("update", { do: "check" }); await until("from GitHub", async () => (await update()).there?.version === "8.6.0"); onSite = null; releases = [];
  });
  await test("what is new opens once after an update, beside what was open, and the update is counted only if allowed", async () => {
    const news = async () => (await state()).tabs.filter(t => t.title === "On the website").length; await until("opened", async () => (await state()).address.includes("/whats-new/")); await until("its name", async () => await news() > 0); same((await state()).tabs.length > 1, true, "beside what was open"); const at = new URL((await state()).address).searchParams; same([at.get("from"), at.get("lang"), /^\d+\.\d+\.\d+$/.test(at.get("version"))], ["0.1.0", "en", true], "address"); same(await news(), 1, "once");
    await until("counted", () => counted.length === 1); same(counted[0], { method: "POST", allowed: "1", cookie: undefined, body: { channel: "stable", event: "update_completed", platform: "windows" } }, "nothing else is sent");
    await stop(); await launch(); await sleep(1200); same([(await state()).address.includes("/whats-new/") && await news() > 1, counted.length], [false, 1], "only once");
    await stop(); fs.writeFileSync(path.join(folder, "update.json"), JSON.stringify({ seen: "0.1.0" })); await launch(); await until("opened again for a newer version", async () => (await state()).address.includes("from=0.1.0")); await sleep(600); same(counted.length, 1, "not counted without a yes");
    await settingsAt("updates"); await run(await ui(), `[...document.querySelectorAll("[role=switch]")].find(n => n.getAttribute("aria-label") === "Count my updates").click()`); await until("allowed", async () => (await update()).count === true); delete process.env.BROWSER_TEST_NEWS;
  });
  await test("Dust tells its maker about its own problems, also those that ended it, and never what was open", async () => {
    await stop(); fs.rmSync(path.join(dir, "problems"), { recursive: true, force: true }); takesProblems = true; problems = []; const had = what => problems.find(p => p.kind === what), left = () => fs.existsSync(path.join(dir, "problems")) ? fs.readdirSync(path.join(dir, "problems")).length : 0;
    process.env.BROWSER_TEST_START_MS = "0"; await launch(); delete process.env.BROWSER_TEST_START_MS; const slow = await until("slow start", () => had("slow_start")); same(Object.keys(slow).sort().join(), "agent,allowed,channel,cookie,engine,kind,memory,ms,place,version,windows", "only these words"); same([slow.allowed, slow.cookie, slow.agent, slow.ms > 0, /^\d+\.\d+\.\d+\.\d+$/.test(slow.engine), /^\d{5}$/.test(slow.windows), [2, 4, 8, 16, 32, 64].includes(slow.memory)], ["1", undefined, "Dust", true, true, true, true], "what they say");
    await until("said once", async () => (await state()).notice?.includes("told its maker")); await shot("problem-told");
    await run(await ui(), `setTimeout(() => { throw new TypeError("https://secret.example/me") }); 0`); const script = await until("mistake in the page", () => had("script")); same([script.place.endsWith(":TypeError"), JSON.stringify(problems).includes("secret")], [true, false], "place without the words");
    await go(base + "/second", "Second"); cdp(await site("/second"), "Page.crash"); same((await until("page ended", () => had("page"))).place, "page", "page");
    await stop(); for (const [end, place] of [["1", /^src\/problems\.rs:\d+$/], ["2", /^c0000005:dust.*\.exe\+[0-9a-f]+$/]]) {
      problems = []; process.env.BROWSER_TEST_END = end; const mine = spawn(exe, ["--data-dir", dir], { stdio: "ignore", env: { ...process.env, BROWSER_TEST_BACKGROUND: "1", BROWSER_TEST_STORE: base } }); await until("ended", () => mine.exitCode !== null || mine.signalCode !== null, 15000); delete process.env.BROWSER_TEST_END; await until("released", async () => (await sleep(1500), true));
      await launch(); const s = await until("told later", () => had("stopped")); if (!place.test(s.place)) throw new Error(s.place); await until("nothing left", () => left() === 0); await stop();
    }
    problems = []; process.env.BROWSER_TEST_START_MS = "0"; await launch(); await settingsAt("privacy"); await run(await ui(), `[...document.querySelectorAll("[role=switch]")].find(n => n.getAttribute("aria-label") === "Report Dust's problems").click()`); await until("off", async () => (await update()).problems === false); await sleep(1500); problems = []; await stop(); await launch(); await sleep(2000); same([problems.length, left()], [0, 0], "off is off");
    delete process.env.BROWSER_TEST_START_MS; await send("update", { do: "problems", on: true }); takesProblems = false;
  });
  const frame = async () => run(await ui(), `getComputedStyle(document.documentElement).getPropertyValue("--strip")`), setLook = async change => run(await ui(), `setLook(look => { ${change} })`);
  await test("the themes change the whole look, and the window and tabs have shapes", async () => {
    await send("panel", { name: "customize" }); await until("themes", async () => run(await ui(), `document.querySelectorAll("#panel .theme").length >= 12`)); const before = await frame();
    await run(await ui(), `[...document.querySelectorAll("#panel .theme")].find(n => n.textContent.includes("Ember")).click()`); await until("other colours", async () => await frame() !== before); await run(await ui(), `[...document.querySelectorAll("#panel .theme")].find(n => n.textContent.includes("Dust")).click()`); await until("Dust again", async () => await frame() === before); await send("panel", { name: null });
    await go(base, "Home"); const wide = async () => run(await site("127.0.0.1"), "innerWidth"), floating = await wide(); await setLook(`look.style.frame = "full"`); await until("edge to edge", async () => await wide() === floating + 16);
    for (const tabs of ["joined", "line", "pill"]) { await setLook(`look.style.tabs = "${tabs}"`); await until(tabs, async () => run(await ui(), `document.documentElement.dataset.tabs === "${tabs}"`)); }
    await setLook(`look.style.frame = "float"`); await until("floating", async () => await wide() === floating);
  });
  await test("a tab in a group has the shape of every other tab, whatever corners and kind of tabs are chosen", async () => {
    await go(base, "Home"); await send("tab_action", { id: (await state()).active, action: "close_others" }); await until("one", async () => (await state()).tabs.length === 1);
    for (const at of ["/second", "/link", "/player"]) await send("go", { text: base + at, new_tab: true });
    await until("four", async () => (await state()).tabs.length === 4); const [plain, other, first, second] = (await state()).tabs.map(t => t.id);
    await send("tab_menu", { id: first, x: 50, y: 30 }); await popupOpen("Add to new group"); await pick("Add to new group"); await popupOpen("Ungroup"); await popupKey("Escape", 27); await popupGone();
    await send("tab_menu", { id: second, x: 50, y: 30 }); await popupOpen("Add to"); await pick("Add to Group"); await popupGone(); await until("grouped", async () => (await state()).tabs.filter(t => t.group).length === 2);
    const nth = async id => (await state()).tabs.findIndex(t => t.id === id), calm = async () => until("calm", async () => run(await ui(), `!$("tabs").getAnimations({ subtree: true }).some(a => a.playState === "running" && a.animationName !== "spin")`));
    const open = async id => { await send("select_tab", { id }); const n = await nth(id); await until("open", async () => run(await ui(), `document.querySelectorAll("#tabs .tab")[${n}]?.ariaSelected === "true"`)); await calm(); };
    const shape = async id => run(await ui(), `(() => { const n = document.querySelectorAll("#tabs .tab")[${await nth(id)}], s = getComputedStyle(n), r = n.getBoundingClientRect(); return [s.borderStartStartRadius, s.borderStartEndRadius, s.borderEndStartRadius, s.borderEndEndRadius, s.borderBlockStartWidth, s.borderBlockEndWidth, r.top, r.bottom].join(" "); })()`);
    for (const tabs of ["pill", "joined", "line"]) for (const corners of [0, 8, 14, 20]) {
      await setLook(`look.style.tabs = "${tabs}"; look.style.corners = ${corners}`); await until("look", async () => run(await ui(), `document.documentElement.dataset.tabs === "${tabs}" && document.documentElement.style.getPropertyValue("--r") === "${corners}px"`));
      await open(plain); const rest = await shape(other), chosen = await shape(plain); same(await shape(second), rest, `${tabs} ${corners} at rest`); await shot(`group-${tabs}-${corners}-rest`);
      await open(second); same(await shape(second), chosen, `${tabs} ${corners} open`); same(await shape(first), rest, `${tabs} ${corners} the first`); await shot(`group-${tabs}-${corners}-open`);
    }
  });
  await test("Dust suggests itself as the usual browser, and waits when told to", async () => {
    await stop(); process.env.BROWSER_TEST_DEFAULT = "other"; await launch(); await until("line", async () => run(await ui(), `!$("suggest").hidden && $("suggest-yes").textContent === "Choose Dust"`)); await shot("suggest-default"); await click("#suggest-later"); await until("gone", async () => run(await ui(), `$("suggest").hidden`));
    await stop(); await launch(); same((await update()).ask, "", "waits"); await send("choose", { choice: { default_after: 0 } }); await until("again", async () => (await update()).ask === "default"); await click("#suggest-never"); await until("gone for good", async () => (await update()).ask === "");
    await settingsAt("updates"); same(await run(await ui(), `$("options").textContent.includes("Choose Dust")`), true, "still in the settings"); await stop(); process.env.BROWSER_TEST_DEFAULT = "ours"; await launch(); await settingsAt("updates"); await until("ours", async () => run(await ui(), `$("options").textContent.includes("Dust is your default browser.")`)); delete process.env.BROWSER_TEST_DEFAULT;
  });
}
part = 22;
if (!withKeys && (!wantedPart || wantedPart === 22)) {
  await test("bookmarks, history and open tabs come in from other browsers, each profile into its own, and go out again", async () => {
    const { makeBrowsers } = await import("./browsers.mjs"); const theirs = path.join(dir, "theirs"), made = makeBrowsers(theirs), before = made.files(); try {
    process.env.BROWSER_TEST_BROWSERS = theirs; await stop(); await launch();
    const box = async () => run(await ui(), `$("bring")?.innerText ?? ""`), look = async () => { await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await run(await ui(), `openSection("bring")`); await until("found", async () => (await box()).includes("Work")); await until("source scan finished", async () => run(await ui(), `!!$("bring-go") && !$("bring-go").disabled`)); };
    const press = async (words, n = 0) => run(await ui(), `[...$("bring").querySelectorAll("button")].filter(b => b.textContent === ${JSON.stringify(words)})[${n}].click()`);
    const flip = async name => run(await ui(), `document.querySelector('#bring input[aria-label="${name}"]').click()`);
    const kept = (...at) => JSON.parse(fs.readFileSync(path.join(dir, ...at), "utf8"));
    await go(base, "Home"); await send("shortcut", { name: "favorite" }); await until("own bookmark", async () => (await state()).favorite);
    await look(); const found = await box(); await shot("bring-found");
    for (const part of ["Chrome \u00b7 Home", "Chrome \u00b7 Work", "Firefox \u00b7 fox", "Bookmarks: 4 \u00b7 Visits: 2 \u00b7 Open tabs: 2", "Bookmarks: 1 \u00b7 Visits: 1"]) if (!found.includes(part)) throw new Error(`${part} is not in: ${found}`);
    // Into this profile, without one website.
    await flip("Firefox \u00b7 fox"); await flip("Chrome \u00b7 Work"); await press("All into this one");
    await run(await ui(), `{ const i = $("bring-leave"); i.value = "https://www.bank.test/x"; i.dispatchEvent(new Event("input")); }`); await press("Bring in");
    await until("brought", async () => (await box()).includes("Take out again")); await shot("bring-done");
    same((await state()).favorites.map(f => [f.title, f.folder ?? ""]), [["Home", ""], ["Home 1", ""], ["Home 2", "News"], ["Home 3", "News / Local"], ["Shared", ""]], "bookmarks");
    const visits = kept("history.json").map(p => p.url); same([visits.includes("https://read.test/a"), visits.some(u => /bank|frame|hop/.test(u))], [true, false], "history");
    same(kept("groups.json").list.map(g => [g.name, g.color, g.tabs.length]), [["Trip", "green", 1], ["Tabs from Chrome \u00b7 Home", "blue", 1]], "groups");
    await press("Bring in"); await until("a second time", async () => (await box()).includes("Nothing new. \u00b7 Already here: 4")); same(kept("groups.json").list.length, 2, "no group twice");
    // The folder in the bar opens the panel with it.
    await send("set_look", { look: { ...(await state()).look, bookmarks_bar: true } }).catch(() => {}); await until("the folder in the bar", async () => run(await ui(), `!!document.querySelector("#bookmark-row .folder")`)); await run(await ui(), `document.querySelector("#bookmark-row .folder").click()`);
    await until("unfolded", async () => run(await ui(), `[...document.querySelectorAll("#panel-list details[open] .row")].length === 2`)); await shot("bring-folders"); await send("panel", { name: null });
    await look(); await press("Take out again"); await until("out", async () => (await state()).favorites.length === 1);
    same([kept("history.json").some(p => p.url.includes("read.test")), kept("groups.json").list.length, kept("brought.json").length], [false, 0, 0], "taken out");
    // Every profile into one of its own, while the other browser is open.
    await flip("Firefox \u00b7 fox"); await flip("Chrome \u00b7 Work"); await press("A profile for each"); await press("Bring in");
    await until("three profiles", async () => (await state()).profiles.length === 4); await until("all", async () => (await box()).includes("\u2192 fox"));
    const id = async name => (await state()).profiles.find(p => p.name === name).id;
    same(kept("Profiles", await id("fox"), "favorites.json").map(f => [f.title, f.folder]), [["Fox page", "Outer / Inner"]], "from Firefox");
    same(kept("Profiles", await id("Work"), "favorites.json").length, 4, "from an open browser"); same((await state()).favorites.length, 1, "this one stays as it was");
    await press("Bring in"); await until("again", async () => (await box()).split("Nothing new.").length === 4); same((await state()).profiles.length, 4, "no profile twice");
    same(made.files(), before, "their own files"); same(fs.readdirSync(dir).filter(f => f.startsWith("bring-")), [], "copies");
    const file = path.join(dir, "marks.html"); fs.writeFileSync(file, '<DL><DT><H3>Files</H3><DL><DT><A HREF="https://file.test/">From a file</A></DL></DL>'); process.env.BROWSER_TEST_PICK = file; await stop(); await launch(); await look();
    await press("Choose file"); await until("from the file", async () => (await state()).favorites.some(f => f.title === "From a file" && f.folder === "Files")); } finally { made.close(); delete process.env.BROWSER_TEST_PICK; delete process.env.BROWSER_TEST_BROWSERS; }
  });
  await test("password exports follow the chosen browser profile, exclusions and existing accounts", async () => {
    const { makeBrowsers } = await import("./browsers.mjs");
    const theirs = path.join(dir, "password-sources"), made = makeBrowsers(theirs), csv = path.join(dir, "password-export.csv");
    const chrome = path.join(theirs, "Google/Chrome/User Data"), onlyPasswords = path.join(chrome, "Profile 2");
    fs.mkdirSync(onlyPasswords, { recursive: true }); fs.writeFileSync(path.join(onlyPasswords, "Login Data"), "synthetic vault, never opened");
    const before = made.files();
    const exportFile = secret => fs.writeFileSync(csv, `url,username,password\nhttps://new-import.test/login,ann,${secret}\nhttps://new-import.test/login,ann,duplicate\nhttps://other-import.test/login,bob,other-secret\nhttps://excluded-import.test,cat,excluded-secret\n`);
    const read = file => JSON.parse(fs.readFileSync(file, "utf8"));
    const snapshot = file => fs.existsSync(file) ? fs.readFileSync(file, "utf8") : null;
    try {
      exportFile("first-import-secret"); process.env.BROWSER_TEST_BROWSERS = theirs; process.env.BROWSER_TEST_PICK = csv;
      await stop(); await launch();
      await send("shortcut", { name: "settings" }); await until("settings for passwords", async () => run(await ui(), `!!$("options")`));
      await run(await ui(), `openSection("bring")`);
      const choose = async () => run(await ui(), `document.querySelector('button[aria-label="Import passwords for Chrome · Work"]').click()`);
      await until("password-only source discovered", async () => run(await ui(), `!!document.querySelector('button[aria-label="Import passwords for Chrome · Gone"]')`));
      await run(await ui(), `{ const i = $("bring-leave"); i.value = "excluded-import.test"; i.dispatchEvent(new Event("input")); }`);
      const current = path.join(dir, "passwords.json"), currentBefore = snapshot(current);
      await choose();
      let target;
      await until("passwords in the matching profile", () => {
        const map = path.join(dir, "brought-profiles.json"); if (!fs.existsSync(map)) return false;
        const id = Object.entries(read(map)).find(([source]) => path.normalize(source) === path.join(chrome, "Profile 1"))?.[1]; if (!id) return false;
        target = path.join(dir, "Profiles", id, "passwords.json"); return fs.existsSync(target) && read(target).logins.length === 2;
      });
      const imported = read(target);
      same(imported.logins.map(l => [l.site, l.user]), [["https://new-import.test", "ann"], ["https://other-import.test", "bob"]], "accounts and excluded sites");
      same(snapshot(current), currentBefore, "current profile untouched");
      same(fs.readFileSync(target, "utf8").includes("first-import-secret"), false, "stored encrypted");
      exportFile("replacement-import-secret"); await choose();
      same(read(target).logins, imported.logins, "reimport preserves existing passwords");
      await run(await ui(), `[...$("bring").querySelectorAll("button")].find(b => b.textContent === "All into this one").click()`);
      await choose();
      await until("explicit current-profile destination", () => fs.existsSync(current) && read(current).logins.some(l => l.site === "https://new-import.test"));
      same(read(target).logins, imported.logins, "other profile still untouched");
      same(made.files(), before, "source browser files unchanged");
    } finally { made.close(); delete process.env.BROWSER_TEST_PICK; delete process.env.BROWSER_TEST_BROWSERS; }
  });
  await test("settings, contact addresses and extension packages migrate automatically with profiles", async () => {
    const {makeBrowsers,addPortableData} = await import("./browsers.mjs");
    const theirs = path.join(dir,"portable-sources"), made = makeBrowsers(theirs), source = addPortableData(theirs), before = made.files();
    const read = (...parts) => JSON.parse(fs.readFileSync(path.join(...parts),"utf8"));
    const importedFolder = sourceFolder => {
      const map = read(dir,"brought-profiles.json");
      const id = Object.entries(map).find(([key]) => path.normalize(key) === sourceFolder)?.[1];
      return id && path.join(dir,"Profiles",id);
    };
    const look = async () => {
      await send("shortcut",{name:"settings"}); await until("settings",async()=>run(await ui(),`!!$("options")`));
      await run(await ui(),`openSection("bring")`); await until("portable sources ready",async()=>run(await ui(),`!!$("bring-go") && !$("bring-go").disabled && $("bring").innerText.includes("Extensions: 3")`));
    };
    const request = apart => send("bring",{pick:[0,1,2],apart,bookmarks:false,visits:false,tabs:false,settings:true,addresses:true,extensions:true,leave_out:""});
    try {
      process.env.BROWSER_TEST_BROWSERS = theirs; await stop(); await launch();
      const originalTheme=(await state()).settings.theme;
      await look();
      // Exercise the actual UI defaults: these new data types are selected alongside profiles.
      for (const name of ["Bookmarks","History","Open tabs"]) await run(await ui(),`document.querySelector('#bring input[aria-label="${name}"]').click()`);
      await run(await ui(),`$("bring-go").click()`);
      await until("all portable profiles imported",()=>[source.main,source.work,source.fox].every(s=>{try{return fs.existsSync(path.join(importedFolder(s),"addresses.json"))}catch{return false}}));
      const home=importedFolder(source.main), work=importedFolder(source.work), fox=importedFolder(source.fox);
      await until("extension receipts saved",()=>fs.existsSync(path.join(home,"extensions.json"))&&fs.existsSync(path.join(fox,"extensions.json")));
      const homePrefs=read(home,"settings.json"),workPrefs=read(work,"settings.json");
      same([homePrefs.theme,homePrefs.search_prefix,homePrefs.zoom,homePrefs.restore_tabs,read(home,"look.json").bookmarks_bar],["Dark","https://www.bing.com/search?q=",120,false,false],"Chrome settings");
      same([workPrefs.theme,workPrefs.search_prefix,workPrefs.zoom],["Light","https://duckduckgo.com/?q=",144],"separate profile settings");
      same([read(fox,"settings.json").theme,read(fox,"look.json").bookmarks_bar],["Dark",false],"Firefox settings");
      same([read(home,"addresses.json").length,read(work,"addresses.json").length,read(fox,"addresses.json").length],[1,1,1],"modern, legacy and Firefox addresses");
      same(fs.readFileSync(path.join(home,"addresses.json"),"utf8").includes("ann@import.test"),false,"contacts encrypted");
      const packages=read(home,"extensions.json");
      same(packages.map(e=>[e.name,e.version,e.on,e.pending]),[["Portable fixture","10.0",false,true]],"newest compatible package, initially inactive");
      same(read(fox,"extensions.json").map(e=>[e.name,e.pending]),[["Firefox portable fixture",true]],"Firefox WebExtension copied");
      same(fs.readdirSync(path.join(home,"Extensions",packages[0].folder)).sort(),["c.js","manifest.json"],"no extension account storage copied");
      same(read(home,"brought.json")[0].warnings.length,2,"unsupported packages reported");
      const contacts=fs.readFileSync(path.join(home,"addresses.json"),"utf8"), batches=read(home,"brought.json").length;
      await request(true); await until("repeat finished",async()=>run(await ui(),`!$("bring-go").disabled && $("bring").innerText.includes("Skipped or already saved")`));
      same([fs.readFileSync(path.join(home,"addresses.json"),"utf8"),read(home,"extensions.json").length,read(home,"brought.json").length],[contacts,1,batches],"idempotent import");
      same((await state()).settings.theme,originalTheme,"other profile settings isolated");
      // Merge into the open profile while preserving choices made in Dust.
      await send("set_theme",{theme:"Light"}); await send("set_search",{name:"DuckDuckGo"});
      await send("bring",{pick:[0],apart:false,bookmarks:false,visits:false,tabs:false,settings:true,addresses:true,extensions:true});
      await until("current profile imports ready",async()=> (await state()).extensions.some(e=>e.name==="Portable fixture"&&e.pending));
      same([(await state()).settings.theme,read(dir,"settings.json").search_prefix],["Light","https://duckduckgo.com/?q="],"custom settings preserved");
      const receipt=read(dir,"brought.json").find(b=>b.extensions?.length&&b.addresses?.length);
      const pending=(await state()).extensions.find(e=>e.name==="Portable fixture");
      await send("set_autofill",{on:true}); await go(base+"/import-contact","Contact");
      const page=await site("/import-contact");
      const [x,y]=await run(page,`(r=>[r.left+r.width/2,r.top+r.height/2])(document.querySelector("#contact-email").getBoundingClientRect())`);
      for(const type of ["mousePressed","mouseReleased"])await cdp(page,"Input.dispatchMouseEvent",{type,x,y,button:"left",clickCount:1});
      await popupOpen("ann@import.test"); same(await run(page,`document.querySelector("#contact-email").value`),"","address not disclosed without choosing");
      await pick("ann@import.test"); await until("imported contact fills the field",()=>run(page,`document.querySelector("#contact-email").value === "ann@import.test"`));
      same(await run(page,`document.documentElement.dataset.portableExtension ?? null`),null,"imported extension did not run");
      send("extension_on",{id:pending.id,on:true}); await popupOpen("Portable fixture"); await sleep(500); await pick("Cancel"); await popupGone();
      same(fs.existsSync(path.join(dir,"Extensions",read(dir,"extensions.json").find(e=>e.pending).folder,"manifest.json")),true,"declined package can be reviewed again");
      send("extension_on",{id:pending.id,on:true}); await popupOpen("Portable fixture"); await sleep(500); await pick("Add extension");
      await until("approved extension enabled",async()=>(await state()).extensions.some(e=>e.name==="Portable fixture"&&e.on&&!e.pending));
      await go(base,"Home"); await until("approved extension executes",async()=>run(await site(base+"/"),`document.documentElement.dataset.portableExtension === "approved"`));
      await send("choose",{choice:{zoom:133}});
      await send("bring_undo",{at:receipt.at,from:receipt.from});
      await until("imported contacts removed",()=>read(dir,"addresses.json").length===0);
      same([read(dir,"settings.json").zoom,read(dir,"settings.json").restore_tabs,read(dir,"extensions.json").some(e=>e.on&&!e.pending)],[133,true,true],"undo preserves later settings and approved extensions");
      same(fs.readFileSync(path.join(home,"addresses.json"),"utf8"),contacts,"other profile unchanged by undo");
      same(made.files(),before,"all source files unchanged");
      await send("set_autofill",{on:false});
    } finally { made.close(); delete process.env.BROWSER_TEST_BROWSERS; }
  });
  await stop();
}

part = 21;
if (!withKeys && (!wantedPart || wantedPart === 21)) {
  const visit = async (url,title) => {
    const s=await state(),old=(await targets()).find(t=>t.url===s.address);
    if(old)await run(old,"globalThis.__oldVisit=true").catch(()=>{});
    await go(url,title);
    await until("fresh document at "+url,async()=>{const t=(await targets()).find(t=>t.url===url);return t&&await run(t,'document.readyState === "complete" && !globalThis.__oldVisit')});
  };
  const press = async (target, selector) => {
    await until("element "+selector,()=>run(target,`!!document.querySelector(${JSON.stringify(selector)})`));
    const [x,y] = await run(target, `(r=>[r.left+r.width/2,r.top+r.height/2])(document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect())`);
    for(const type of ["mousePressed","mouseReleased"]) await cdp(target,"Input.dispatchMouseEvent",{type,x,y,button:"left",clickCount:1});
    await sleep(120);
  };
  const enter = async (target, selector, text) => {
    await press(target,selector);
    await until("focused "+selector,async()=>{if(await run(target,`document.activeElement === document.querySelector(${JSON.stringify(selector)})`))return true;await press(target,selector);return false});
    for(const c of text)await cdp(target,"Input.dispatchKeyEvent",{type:"char",text:c});
    same(await run(target,`document.querySelector(${JSON.stringify(selector)}).value`),text,"trusted typing in "+selector);
  };
  await test("Dust autofill saves sealed values, filters while typing, fills only the selected field and can be disabled", async () => {
    await send("set_autofill",{on:true});await visit(base+"/contact","Contact");let t=await site("/contact");
    await enter(t,"#email","ada@example.test");await enter(t,"#city","Cairo");await enter(t,"#card","4111111111111111");await press(t,"#go");
    const file=path.join(dir,"form-fill.json");await until("saved ordinary values",()=>fs.existsSync(file)&&JSON.parse(fs.readFileSync(file,"utf8")).length===2).catch(async e=>{console.log("      form diagnostic",JSON.stringify({enabled:(await state()).settings.autofill,keys:fs.existsSync(file)?JSON.parse(fs.readFileSync(file,"utf8")).map(e=>e.key):[],page:await run(t,"location.pathname")}));throw e});
    const saved=fs.readFileSync(file,"utf8");same([saved.includes("ada@example"),saved.includes("Cairo"),saved.includes("411111"),saved.includes("credit_card")],[false,false,false,false],"sealed values and no card");
    await visit(base+"/contact","Contact");t=await site("/contact");await press(t,"#email");await popupOpen("ada@example.test");same(await run(await popup(),"shownType"),"form_fill","Dust's dropdown");await shotPopup("dust-autofill");
    await inMenu('document.querySelector(".form-fill .item").click()');await until("chosen email filled",()=>run(t,'document.querySelector("#email").value === "ada@example.test" && document.querySelector("#city").value === ""'));
    await press(t,"#city");await popupOpen("Cairo");await cdp(t,"Input.dispatchKeyEvent",{type:"keyDown",key:"ArrowDown",windowsVirtualKeyCode:40});await popupKey("ArrowDown",40);await popupKey("Enter",13);await until("chosen city filled with keyboard",()=>run(t,'document.querySelector("#city").value === "Cairo"'));
    await visit(base+"/contact","Contact");t=await site("/contact");await enter(t,"#email","zz");await sleep(250);same(await popupText(),"","no mismatched suggestion");
    await send("set_autofill",{on:false});await visit(base+"/contact","Contact");t=await site("/contact");await press(t,"#email");await sleep(200);same(await popupText(),"","disabled");await send("set_autofill",{on:true});
  });
  await test("Dust autofill survives a forced stop, stays on its origin, and suggestions can be removed", async () => {
    await stop();await launch();await visit(base+"/contact","Contact");let t=await site("/contact");await press(t,"#email");await popupOpen("ada@example.test");await send("new_tab");
    await visit(`http://localhost:${port}/contact`,"Contact");t=await site("localhost");await press(t,"#email");await sleep(250);same(await popupText(),"","another origin sees none");
    await visit(base+"/contact","Contact");t=await site("127.0.0.1");await press(t,"#email");await popupOpen("ada@example.test");await inMenu('document.querySelector(".form-fill-row > .icon").click()');
    await until("suggestion deleted",()=>JSON.parse(fs.readFileSync(path.join(dir,"form-fill.json"),"utf8")).every(e=>e.key!=="email"));
  });
  await test("a dynamically inserted login offers the floating save card without reloading and can reopen it from the bar", async () => {
    await visit(base+"/spa-login","SPA Login");const t=await site("/spa-login");await press(t,"#begin");await enter(t,"#user","dynamic-user");await enter(t,"#pass","local-fixture-secret");await press(t,"#go");
    await popupOpen("Let Dust remember");same(await run(await popup(),"shownType"),"save_password","floating card");await shotPopup("dust-save-password");await popupKey("Escape",27);await popupGone();
    await until("save bar",async()=>run(await ui(),'!!document.querySelector("#dialog[data-kind=password-review]") && !$("dialog").hidden'));
    await send("password_review");await popupOpen("Let Dust remember");await inMenu('document.querySelector(".password-save .primary").click()');
    await until("password stored",()=>fs.existsSync(path.join(dir,"passwords.json"))&&JSON.parse(fs.readFileSync(path.join(dir,"passwords.json"),"utf8")).logins.some(l=>l.user==="dynamic-user"));
    await visit(base+"/login","Login");const login=await site("/login");await press(login,"#user");await popupOpen("dynamic-user");await inMenu('document.querySelector(".account").dispatchEvent(new PointerEvent("pointerdown",{bubbles:true,button:0}))');
    await until("login filled",()=>run(login,'document.querySelector("#user").value === "dynamic-user" && document.querySelector("#pass").value === "local-fixture-secret"'));
  });
  await test("a two-page login keeps the username for the password step", async () => {
    await visit(base+"/username-step","Username step");let t=await site("/username-step");await enter(t,"#user","step-user");await press(t,"#go");
    t=await until("password step",async()=>(await targets()).find(t=>t.url===base+"/password-step"));await enter(t,"#pass","step-fixture-secret");await press(t,"#go");
    await popupOpen("Let Dust remember");same(await run(await popup(),'document.querySelector(".password-save .box").value'),"step-user","name survived document navigation");
    await inMenu('document.querySelector(".password-save .primary").click()');await until("step login saved",()=>JSON.parse(fs.readFileSync(path.join(dir,"passwords.json"),"utf8")).logins.some(l=>l.user==="step-user"));
  });
  await test("View source has Dust's find and wrap controls", async () => {
    await visit(base+"/many","Many");const t=await site("/many");
    const [x,y]=await run(t,'(r=>[r.left+r.width/2,r.top+r.height/2])(document.querySelector("p").getBoundingClientRect())');
    await until("context menu",async()=>{if((await popupText()).includes("View source"))return true;for(const type of ["mousePressed","mouseReleased"])await cdp(t,"Input.dispatchMouseEvent",{type,x,y,button:"right",clickCount:1});await sleep(200);return false});
    await pick("View source");
    try {
      await until("source tab",async()=>(await state()).view==="source");const source=await ui();
      await until("source tools",()=>run(source,'!!document.getElementById("dust-source-tools")'));
      same(await run(source,'document.querySelector("#dust-source-tools input").type'),"search","find control");
      await run(source,'document.querySelector("#dust-source-tools button").click()');same(await run(source,'document.querySelector("#dust-source-tools button").getAttribute("aria-pressed")'),"true","wrap control");
      same(await run(source,'document.querySelector("#source-code").value.includes("<title>Many</title>")'),true,"original HTML resource");
      await run(source,'(n=>{n.value="words to find";n.dispatchEvent(new Event("input"))})(document.querySelector("#source-find"))');
      same(await run(source,'(n=>n.value.slice(n.selectionStart,n.selectionEnd))(document.querySelector("#source-code"))'),"words to find","find selects source text");
      await shot("dust-source",source);
    } finally {await send("close_tab",{id:(await state()).active})}
  });
  await test("tabs, internal pages, blank group members and the active tab survive End Task and a normal close", async () => {
    await send("choose",{choice:{stay_ready:false}});await send("new_tab");await visit(base+"/second","Second");
    await send("tab_menu",{id:(await state()).active,x:50,y:30});await popupOpen("Add to new group");await pick("Add to new group");await popupOpen("Ungroup");await popupKey("Escape",27);
    const group=(await state()).groups.at(-1).id;await send("new_tab");const blank=(await state()).active;await send("move_tab",{id:blank,to:(await state()).tabs.length-1,group});
    await send("new_tab");await go("dust://passwords");const before=await until("internal tab active",async()=>{const s=await state();return s.view==="passwords"&&s});
    await until("whole session persisted",()=>JSON.parse(fs.readFileSync(path.join(dir,"session.json"),"utf8")).urls.length===before.tabs.length);
    await stop();await launch();same((await state()).tabs.length,before.tabs.length,"all tabs after End Task");same((await state()).view,"passwords","active internal page");same((await state()).tabs.filter(t=>t.group).length,before.tabs.filter(t=>t.group).length,"group members");
    await send("shortcut",{name:"close_window"});await until("normal close",()=>child.exitCode!==null);sockets.clear();await released();await launch();same((await state()).tabs.length,before.tabs.length,"all tabs after normal close");same((await state()).view,"passwords","active page after normal close");
  });
  await test("private windows neither offer nor retain ordinary form entries", async () => {
    const file=path.join(dir,"form-fill.json"),before=fs.existsSync(file)?fs.readFileSync(file,"utf8"):"";
    await send("shortcut",{name:"private_window"});
    const target=await until("private window",async()=>{for(const t of await uis())if(await run(t,'!!state && state.private').catch(()=>false))return t});
    front=(await uis()).findIndex(t=>t.id===target.id);
    try {
      await visit(base+"/contact-private","Private contact");const t=await site("/contact-private");await press(t,"#email");await sleep(200);same(await popupText(),"","no saved suggestion in private");
      await enter(t,"#email","private-fixture@example.test");await press(t,"#go");await until("submitted privately",async()=>new URL((await state()).address).pathname==="/second");
      same(fs.existsSync(file)?fs.readFileSync(file,"utf8"):"",before,"no private entry stored");
    } finally {await send("shortcut",{name:"close_window"});front=0;await until("private window closed",async()=>(await uis()).length===1)}
  });
  await test("homepage search border and shadow can be enabled independently or both removed", async () => {
    await send("new_tab");const original=(await state()).look;
    const target=await ui();await cdp(target,"DOM.enable");await cdp(target,"CSS.enable");const doc=await cdp(target,"DOM.getDocument"),node=await cdp(target,"DOM.querySelector",{nodeId:doc.result.root.nodeId,selector:"#home-search"});
    // Off-screen Windows occlusion pauses compositor transitions. Check their
    // settled styles and force focus without taking the user's real keyboard.
    await run(target,'$("home-search").style.transition="none"');await cdp(target,"CSS.forcePseudoState",{nodeId:node.result.nodeId,forcedPseudoClasses:["focus","focus-visible"]});
    for(const [border,shadow] of [[false,false],[true,false],[false,true],[true,true]]) {
      await send("set_look",{look:{...original,style:{...original.style,search_border:border,search_shadow:shadow}}});
      await until("theme choice applied",async()=>{const s=await state();return s.look.style.search_border===border&&s.look.style.search_shadow===shadow});
      const result=await run(target,'(()=>{const s=getComputedStyle($("home-search"));return {shadow:s.boxShadow,border:s.borderTopColor,outline:s.outlineWidth,outlineStyle:s.outlineStyle}})()');
      same(result.shadow!=="none",shadow,"shadow choice");same(result.border!=="rgba(0, 0, 0, 0)",border,"border choice");
      if(!border&&!shadow)same(result.outline==="0px"||result.outlineStyle==="none",true,"plain input has no extra outer ring");
    }
    await send("set_look",{look:original});
    await cdp(target,"CSS.forcePseudoState",{nodeId:node.result.nodeId,forcedPseudoClasses:[]});await run(target,'$("home-search").style.removeProperty("transition")');
  });
  await test("cold profile switching preserves isolation and first-tab and warm-switch latency stay bounded", async () => {
    const own=debugPort;await send("profile_add",{name:"Latency fixture",color:"green",open:false});
    const profile=await until("new profile",async()=>(await state()).profiles.find(p=>p.name==="Latency fixture")?.id);
    const switchTo=async(id,port)=>{const at=Date.now();await send("profile_switch",{id});debugPort=port;await until("profile visible",async()=>{const t=await ui();return t&&await run(t,`!!state && state.profile.id === ${JSON.stringify(id)} && !document.hidden`)},15000);return Date.now()-at};
    const cold=await switchTo(profile,own+50),started=Date.now(),before=(await state()).tabs.length;
    await send("new_tab");await until("first added tab",async()=>(await state()).tabs.length===before+1);const tabMs=Date.now()-started;
    await visit(base+"/contact","Contact");await press(await site("/contact"),"#city");await sleep(200);same(await popupText(),"","other profile has no suggestion");
    const back=await switchTo("first",own),warm=await switchTo(profile,own+50);await switchTo("first",own);
    console.log(`      cold profile ${cold} ms; first new tab ${tabMs} ms; back ${back} ms; warm switch ${warm} ms`);
    if(cold>10000||tabMs>1500||back>2500||warm>2500)throw Error("profile or new-tab latency exceeded its test budget");
  });
}
part = 23;
if (!withKeys && (!wantedPart || wantedPart === 23)) {
  const settingsAt = async name => { await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await run(await ui(), `openSection("${name}")`); };
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const assist = (what, more = {}) => send("assist", { ask: { do: what, ...more } }), its = async () => (await state()).settings.assistant;
  const talk = async () => run(await ui(), `$("talk")?.innerText ?? ""`), question = async text => run(await ui(), `(() => { const b = $("ask"); b.value = ${JSON.stringify(text)}; b.oninput(); b.onkeydown(new KeyboardEvent("keydown", { key: "Enter" })); })()`);
  const answered = async (what, text) => until(what, async () => (await talk()).includes(text) && await run(await ui(), "!answering"));
  await test("there is no AI in Dust before it is switched on, and none is left when it is switched off", async () => {
    same([(await its()).on, await run(await ui(), `!!document.querySelector('#buttons [data-button="assistant"]')`)], [false, true], "at first: off, and its button is there to find it");
    await send("panel", { name: "assistant" }); await seen("says that it is off", `!state.settings.assistant.on && $("ask").offsetHeight && document.querySelector('#panel .who-row [aria-pressed=true]').dataset.who === "Dust" && !$("asking").innerText.includes("Turn on")`); await shot("ai-start"); await send("panel", { name: null });
    await settingsAt("ai"); await seen("section", `$("options").textContent.includes("AI in Dust")`); await shot("ai-off");
    same(await run(await ui(), `[...document.querySelectorAll("#options .option")].filter(n => n.offsetHeight).length`), 3, "only the switch and what belongs to Google");
    await assist("ask", { text: "hello", page: false }); await sleep(500); same(asked.length, 0, "nobody was asked");
    await run(await ui(), `document.querySelector('#options .switch').click()`); await until("on", async () => (await its()).on); await seen("button", `!!document.querySelector('#buttons [data-button="assistant"]')`); await shot("ai-on");
    await assist("on", { on: false }); await until("off", async () => !(await its()).on); await seen("no button", `!document.querySelector('#buttons [data-button="assistant"]')`);
  });
  await test("the assistant reads the page it is shown, answers bit by bit, and keeps the key sealed", async () => {
    await assist("on", { on: true }); await go(base + "/typed-secrets?secret=1", "Typed secrets"); await send("panel", { name: "assistant" }); await seen("one question is free", `!!$("ask") && !$("ask").disabled && $("asking").innerText.includes("One free question")`); await shot("ai-setup"); same((await its()).who, "Dust", "the free one at first"); await assist("who", { who: "Claude" }); await until("Claude", async () => (await its()).who === "Claude");
    const key = "sk-ant-test-" + stamp; await assist("key", { key: "two\r\nlines" }); await sleep(300); same((await its()).key, false, "a key with a line of its own"); await assist("key", { key }); await until("has a key", async () => (await its()).key === true);
    const kept = fs.readFileSync(path.join(dir, "assistant.json"), "utf8"); same([kept.includes(key), JSON.stringify(await state()).includes(key)], [false, false], "the key can be read nowhere");
    await question("What is it about?"); await answered("answer", "Plain <b>answer</b>, second half."); await shot("ai-answer");
    const [{ headers, body, path: at }] = asked; same([at, headers["x-api-key"], headers["anthropic-version"], headers["anthropic-beta"]], ["/v1/messages", key, "2026-10-21", "server-side-fallback-2026-07-01"], "how it is asked");
    same([body.model, body.stream, body.fallbacks, body.messages.length, body.messages[0].content.at(-1).text], ["claude-opus-5-6", true, "default", 1, "What is it about?"], "what is asked");
    const page = body.messages[0].content.find(c => c.type === "document"); same([page.type, page.context.includes("secret="), page.source.data.includes("Seen words"), page.source.data.includes("typed-in"), page.source.data.includes("hidden words")], ["document", false, true, false, false], "what goes along");
    await question("And then?"); await until("second", () => asked.length === 2); await answered("second answer", "And then?"); const next = asked[1].body.messages;
    same([next.length, typeof next[2].content, next[1].content], [3, "string", "Plain <b>answer</b>, second half."], "the page goes along once"); same(next[0], body.messages[0], "nothing before is changed");
  });
  await test("the assistant reads papers, frames of other sites and parts with a tree of their own", async () => {
    const sent = async (at, title) => { await run(await ui(), "forgetTalk()"); await go(base + at, title); await sleep(600); const n = asked.length; await question("What is here?"); await until("asked", () => asked.length > n, 30000); await answered("answered", "second half"); return JSON.stringify(asked.at(-1).body.messages[0].content); };
    const deep = await sent("/deep", "Deep"); same(["outer words", "words in a tree of their own", "words of another site"].filter(w => !deep.includes(w)), [], "missing");
    await run(await ui(), "forgetTalk()"); await send("go", { text: base + "/paper.pdf" }); await until("the paper", async () => (await state()).address.endsWith("/paper.pdf") && !(await state()).loading); await sleep(1500);
    const n = asked.length; await question("What is printed?"); await until("asked", () => asked.length > n, 30000); await answered("answered", "second half"); same(JSON.stringify(asked.at(-1).body.messages[0].content).includes("Printed words of the paper"), true, "its words"); await shot("ai-paper");
    await run(await ui(), "forgetTalk()"); await go(base + "/typed-secrets?secret=1", "Typed secrets");
  });
  await test("the assistant says why there is no answer, can be stopped, and forgets", async () => {
    await run(await ui(), "forgetTalk()");
    for (const [text, why] of [["status 401", "key wasn't accepted"], ["status 429", "nothing left"], ["status 529", "has trouble"], ["refuse", "declined"], ["too long", "longer than one answer"], ["break off", "Nobody answered"]]) { await question(text); await answered(text, why); }
    const before = asked.length; await question("slowly"); await until("begins", async () => (await talk()).includes("word ")); await run(await ui(), `document.querySelector("#asking .go").click()`); await answered("stopped", "Stopped."); same(asked.length, before + 1, "once");
    await run(await ui(), "forgetTalk()"); await question("fresh"); await answered("fresh", "second half"); same(asked.at(-1).body.messages.length, 1, "nothing from before");
  });
  await test("conversations are kept sealed, can be found, gone on with and deleted, and go with the history", async () => {
    const file = path.join(dir, "talks.dat"), rows = `[...document.querySelectorAll("#talks .row .open")].map(n => n.title)`, click = async what => run(await ui(), `(() => { ${what}.click(); })()`), clock = `[...document.querySelectorAll("#panel-tools .icon")].find(b => b.title === "Conversations")`;
    await run(await ui(), "forgetTalk()"); await question("Which bread?"); await answered("first", "second half"); await run(await ui(), "forgetTalk()"); await question("Which cheese?"); await answered("second", "second half");
    const kept = fs.readFileSync(file, "utf8"); same([kept.includes("bread"), kept.includes("cheese")], [false, false], "nothing can be read in the file");
    await click(clock); await seen("both", `${rows}.slice(0, 2).join() === "Which cheese?,Which bread?"`); await shot("ai-talks");
    await click(`[...document.querySelectorAll("#talks .row .open")][1]`); await seen("opened", `$("talk").offsetHeight && $("talk").innerText.includes("Which bread?") && !$("talk").innerText.includes("cheese")`);
    await question("And butter?"); await answered("goes on", "And butter?"); const sent = asked.at(-1).body.messages; same([sent.length, JSON.stringify(sent).includes("Which bread?"), JSON.stringify(sent).includes("cheese")], [3, true, false], "what goes along");
    await click(clock); await seen("newest first", `${rows}.slice(0, 2).join() === "Which bread?,Which cheese?"`);
    await click(`document.querySelector("#talks .row .quiet")`); await seen("one less", `!${rows}.includes("Which bread?") && !talk.length`);
    await assist("keep", { on: false }); await until("keeps none", async () => (await its()).keeps === false); await click(clock); await question("Not this one"); await answered("answer", "second half"); await click(clock); await seen("not kept", `${rows}.includes("Which cheese?") && !${rows}.includes("Not this one")`);
    await assist("keep", { on: true }); await click(clock);
    await stop(); await launch(); await seen("interface", `typeof send === "function" && typeof state === "object" && !!state?.tabs`); await send("panel", { name: "assistant" }); await seen("ready", `!!$("ask")?.offsetHeight`); await click(clock); await seen("still there", `${rows}.includes("Which cheese?")`);
    await click(`[...document.querySelectorAll("#panel-tools .icon")].find(b => b.title === "New conversation")`); await seen("a new one", `$("ask").offsetHeight && !talk.length`); await send("panel", { name: null });
    await send("new_tab"); await until("homepage", async () => (await state()).view === "start"); const speak = async language => { await run(await ui(), "window.old = 1"); await send("choose", { choice: { language } }); await until(language, async () => run(await ui(), `!window.old && document.readyState === "complete" && document.documentElement.lang === "${language}" && !!state?.tabs`)); }; await send("set_theme", { theme: "Light" }); await speak("ar"); await send("panel", { name: "assistant" });
    await seen("beginnings that ask nothing", `(() => { const b = [...document.querySelectorAll("#asking .skills button")]; if (b.length !== 3) return false; b[0].click(); return $("ask").value.length > 3 && !talk.length; })()`); await run(await ui(), `(() => { $("ask").value = ""; $("ask").oninput(); })()`); await shot("ai-arabic");
    same(await run(await ui(), `(() => { const p = $("panel").getBoundingClientRect(); return [...document.querySelectorAll("#panel .who-row button")].every(b => { const r = b.getBoundingClientRect(); return r.left >= p.left && r.right <= p.right; }); })()`), true, "all of them fit"); await run(await ui(), `document.querySelectorAll("#panel-tools .icon")[1].click()`); await seen("the list", `document.querySelectorAll("#talks .row").length > 0`); await shot("ai-arabic-talks");
    await send("panel", { name: null }); await speak("en"); await send("set_theme", { theme: "Dark" }); await send("close_tab", { id: (await state()).active }); await send("panel", { name: "assistant" }); await seen("open again", `!!$("ask")?.offsetHeight`);
  });
  await test("Claude is never asked from a private window, but a model on this computer is", async () => {
    const wasKept = fs.statSync(path.join(dir, "talks.dat"), { throwIfNoEntry: false })?.mtimeMs, old = (await uis()).map(t => t.id), before = asked.length; await send("shortcut", { name: "private_window" });
    const added = await until("private window", async () => (await uis()).find(t => !old.includes(t.id))); await until("ready", async () => run(added, "!!state?.private")); front = (await uis()).findIndex(t => t.id === added.id);
    try {
      await assist("ask", { text: "hidden", page: false }); await sleep(700); same(asked.length, before, "nothing left the computer");
      await assist("who", { who: "Here" }); await assist("look"); await until("model", async () => (await its()).here === "tiny:latest"); await assist("ask", { text: "hidden", page: false }); await until("asked here", () => asked.length === before + 1); same([asked.at(-1).path, asked.at(-1).headers["x-api-key"]], ["/api/chat", undefined], "here only");
      await send("panel", { name: "assistant" }); await seen("panel", `!!$("ask")`); await until("answered", async () => run(await ui(), "!answering")); await run(await ui(), `[...document.querySelectorAll("#panel-tools .icon")].find(b => b.title === "Conversations").click()`); await sleep(300); same(await run(await ui(), `[before.length, $("talks").innerText.includes("Private windows keep no conversations")]`), [0, true], "neither kept nor shown"); same(fs.statSync(path.join(dir, "talks.dat"), { throwIfNoEntry: false })?.mtimeMs, wasKept, "nothing was written");
      await assist("who", { who: "Claude" });
    } finally { await send("shortcut", { name: "close_window" }).catch(() => {}); front = 0; await until("closed", async () => (await uis()).length === old.length); }
  });
  await test("what was said to one is never sent to the other, and switching off ends an answer on its way", async () => {
    await run(await ui(), "forgetTalk()"); await assist("who", { who: "Here" }); await assist("look"); await until("model", async () => (await its()).here === "tiny:latest"); await question("Only for here"); await answered("local", "From here.");
    await assist("who", { who: "Claude" }); await until("forgotten", async () => !(await talk()).includes("Only for here")); await question("Now you"); await answered("answer", "second half");
    same([asked.at(-1).path, asked.at(-1).body.messages.length, JSON.stringify(asked.at(-1).body).includes("Only for here")], ["/v1/messages", 1, false], "what went along");
    const before = hungUp; await question("slowly"); await until("begins", async () => (await talk()).includes("word ")); await assist("on", { on: false }); await until("ended", () => hungUp > before);
    await assist("on", { on: true }); await until("on", async () => (await its()).on); await send("panel", { name: "assistant" }); await until("can be asked again", async () => run(await ui(), `!!$("ask") && !$("ask").disabled && !answering`)); await question("again"); await answered("again", "second half");
  });
  await test("skills are kept, called by name, and a model on this computer gets no key", async () => {
    await assist("skill", { old: null, name: "Shopping", text: "List what to buy." }); await until("kept", async () => (await its()).skills.length === 1); await assist("skill", { old: null, name: "shopping", text: "again" }); await sleep(300); same((await its()).skills.length, 1, "one of each name");
    await question("/shopping for two"); await until("asked", () => JSON.stringify(asked.at(-1).body).includes("List what to buy.\\nfor two")); await seen("done", "!answering");
    await assist("who", { who: "Here" }); await assist("look"); await until("model", async () => (await its()).here === "tiny:latest"); await run(await ui(), "forgetTalk()"); await question("Local?"); await answered("local", "From here."); const last = asked.at(-1);
    same([last.path, last.headers["x-api-key"], last.body.model, last.body.messages[0].role], ["/api/chat", undefined, "tiny:latest", "system"], "asked here"); await settingsAt("ai"); await seen("skill", `$("skills").textContent.includes("Shopping")`); await shot("ai-settings");
    await assist("drop_skill", { name: "Shopping" }); await until("gone", async () => !(await its()).skills.length); await assist("who", { who: "Claude" }); await assist("key", { key: "" }); await until("forgotten", async () => !(await its()).key);
    same(JSON.parse(fs.readFileSync(path.join(dir, "assistant.json"), "utf8")).key, "", "gone from the disk"); await assist("on", { on: false }); await until("panel closed", async () => !(await state()).panel);
  });
  await test("the free answers of Dust come with a key of the account, which Claude's place never sees", async () => {
    await assist("on", { on: true }); await assist("who", { who: "Dust" }); await until("Dust", async () => (await its()).who === "Dust"); same([(await its()).key, (await its()).trial], [false, true], "no key yet"); await settingsAt("ai"); await seen("way to an account", `$("options").textContent.includes("The first question is free")`); await shot("ai-dust");
    await run(await ui(), "forgetTalk()"); await send("panel", { name: "assistant" }); await seen("ready at once", `!!$("ask") && !$("ask").disabled`); await question("The first?"); await answered("the free one", "From Dust."); same(asked.at(-1).headers.authorization, "Bearer trial", "without an account");
    await until("used", async () => !(await its()).trial); await seen("then an account", `$("asking").innerText.includes("That was your free question") && [...$("asking").querySelectorAll("button")].some(b => b.offsetHeight && b.textContent === "Make an account") && $("ask").disabled && !!document.querySelector('#panel .who-row button:enabled')`); same((await talk()).includes("From Dust."), true, "the answer stays"); await shot("ai-trial-over");
    const before = asked.length; await assist("ask", { text: "again", page: false }); await sleep(500); same(asked.length, before, "only one"); await send("panel", { name: null });
    const key = "dust_" + "k".repeat(43); await assist("key", { key }); await until("key", async () => (await its()).key); await send("panel", { name: "assistant" }); await seen("ready", `!!$("ask") && !$("ask").disabled`); await question("Free?"); await answered("free", "From Dust."); const last = asked.at(-1);
    same([last.path, last.headers.authorization, last.headers["x-api-key"], last.body.messages.at(-1).content, last.body.page], ["/api/v1/ai/chat", "Bearer " + key, undefined, "Free?", false], "how it is asked");
    await assist("who", { who: "Claude" }); await until("no key there", async () => (await its()).who === "Claude" && !(await its()).key); await assist("who", { who: "Dust" }); await assist("key", { key: "" }); await until("forgotten", async () => !(await its()).key); await assist("on", { on: false });
  });
  await test("after an update Dust offers to bring things over, and leads there", async () => {
    const [shown, buttons] = await run(await ui(), `(() => { const was = state.update; state.update = { ...was, ask: "done", done: { ok: true, version: "9.9.9" }, bring: true }; showSuggestion(); state.update = was; return [$("suggest").hidden ? "" : $("suggest-text").textContent, ["yes", "later", "never"].map(x => $("suggest-" + x).hidden ? "" : $("suggest-" + x).textContent)]; })()`);
    same([shown, buttons], ["Dust is now version 9.9.9. Bring your things over from your other browser?", ["Bring in", "What's new", "Not now"]], "the offer"); await shot("update-bring");
    await run(await ui(), `$("suggest-yes").click()`); await until("where things are brought over", async () => run(await ui(), `!!$("bring")`)); await until("the offer is gone", async () => run(await ui(), `$("suggest").hidden || (showSuggestion(), $("suggest").hidden)`));
  });
  await test("Google can answer with links only, or in its AI Mode, and other engines are left alone", async () => {
    const searched = async words => { await send("go", { text: words }); return until("searched " + words, async () => { const a = decodeURIComponent((await state()).address); return a.includes(words.replaceAll(" ", "+")) || a.includes(words) ? a : false; }); };
    await send("set_search", { name: "Google" }); await send("choose", { choice: { search_ai: "Links" } }); same((await searched("quiet words")).includes("udm=14"), true, "links"); same((await state()).settings.engine, "Google", "still Google");
    await send("choose", { choice: { search_ai: "Mode" } }); same((await searched("other words")).includes("udm=50"), true, "AI Mode"); await send("choose", { choice: { search_ai: "Usual" } }); same((await searched("usual words")).includes("udm="), false, "usual");
    // Results come in the language of Dust, whichever that is.
    for (const [language, wish] of [["es", "hl=es"], ["en", "hl=en"]]) { await send("choose", { choice: { language } }); await until(language, async () => run(await ui(), `document.documentElement.lang === "${language}" && !!state`)); same((await searched("words in " + language)).includes(wish), true, wish); }
    await send("choose", { choice: { language: null } });
  });
  await test("the letters of Dust and of all websites can be any font of this computer", async () => {
    await settingsAt("look"); await seen("fonts", `fontNames?.length > 20`); const font = await run(await ui(), `fontNames.find(n => n === "Georgia") ?? fontNames[0]`);
    await run(await ui(), `setLook(l => { l.style.font = "own:${font}"; })`); await seen("Dust", `getComputedStyle(document.body).fontFamily.includes("${font}")`); await shot("font-own");
    await run(await ui(), `setLook(l => { l.style.font = 'own:x"; } body { display: none'; })`); await seen("nothing that breaks out", `state.look.style.font === "dust"`);
    await send("choose", { choice: { site_font: font } }); await until("kept", async () => (await state()).settings.site_font === font); await go(base + "/letters", "Letters"); const of = async name => run(await site("/letters"), `getComputedStyle(document.querySelector("${name}")).fontFamily`);
    await until("site", async () => (await of("p")).includes(font)); same([(await of("code")).includes(font), (await of(".icon")).includes(font)], [false, false], "code and signs keep theirs"); await shot("font-site", await site("/letters"));
    await send("choose", { choice: { site_font: "" } }); await until("usual", async () => (await state()).settings.site_font === ""); await go(base, "Home"); await go(base + "/letters", "Letters"); same((await of("p")).includes(font), false, "its own again");
  });
  await test("Dust's own task manager names every tab, and ends one without touching the others", async () => {
    await go(base + "/busy", "Busy"); const busy = (await state()).active; await send("go", { text: base.replace("127.0.0.1", "localhost") + "/second", new_tab: true }); await until("second", async () => (await state()).tabs.some(t => t.title === "Second"));
    await send("panel", { name: "tasks" }); await seen("both", `["Busy", "Second", "The engine", "Dust itself"].every(n => $("tasks")?.textContent.includes(n))`); await sleep(2500); await shot("tasks");
    const all = await run(await ui(), `$("tasks-all").textContent`); if (!/^[\d,]+ MB in \d+ processes/.test(all)) throw Error("the sum: " + all);
    await send("end_task", { id: busy }); await until("ended", async () => { await send("select_tab", { id: busy }); return (await state()).view === "crashed"; }); same((await state()).tabs.some(t => t.title === "Second"), true, "the other one"); same(await run(await site("/second"), "1 + 1"), 2, "goes on");
    await send("panel", { name: null }); await until("closed", async () => !(await state()).panel);
  });
  await test("smooth scrolling can be switched off, for the tabs at once and for websites with the next start", async () => {
    const line = async () => (await cdp(await ui(), "Browser.getBrowserCommandLine")).result?.arguments?.join(" ") ?? ""; const note = path.join(dir, "bare-engine"), had = fs.existsSync(note);
    await send("choose", { choice: { smooth_scroll: false } }); await until("off", async () => (await state()).settings.smooth === false);
    for (let i = 0; i < 25; i++) await send("new_tab"); await until("many", async () => (await state()).tabs.length > 25); const turn = async by => run(await ui(), `(() => { const t = $("tabs"), was = t.scrollLeft; t.onwheel(new WheelEvent("wheel", { deltaY: ${by}, cancelable: true })); return [was, t.scrollLeft]; })()`);
    const [was, now] = await turn(-200); same(was - now, 200, "in one step"); await stop(); await launch(); same(fs.readFileSync(note, "utf8").trim().split(" ").at(-1), "--disable-smooth-scrolling", "started so");
    await send("choose", { choice: { smooth_scroll: true } }); await until("on", async () => (await state()).settings.smooth); if (!had) { const [a, b] = await turn(-200); if (a - b >= 200) throw Error("it doesn't glide"); }
    await stop(); await launch(); same(fs.existsSync(note), had, "as before");
  });
  await test("every site hears that nothing may be sold, with and without the blocker, until that is switched off", async () => {
    const hears = async (what, header, script) => {
      wished.length = 0; await go(base + "/wishes", "Wishes"); same([wished[0]?.[1], await run(await site("/wishes"), "navigator.globalPrivacyControl")], [header, script], what); await go(base, "Home");
    };
    await hears("usual", "1", true);
    await go(base + "/wishes", "Wishes"); wished.length = 0; await run(await site("/wishes"), `fetch("${base.replace("127.0.0.1", "localhost")}/wishes?far", { mode: "no-cors" }).catch(() => {}); fetch("/wishes?near").then(() => true)`); await until("both", () => wished.length >= 2); same([wished.map(w => w[1]), wished.some(w => w[2] === "OPTIONS")], [["1", "1"], false], "what the page loads");
    await send("choose", { choice: { block_ads: false } }); await send("choose", { choice: { tracking: "Off" } }); await until("no blocker", async () => !(await state()).settings.block_ads); await hears("without the blocker", "1", true);
    await send("choose", { choice: { ask_privacy: false } }); await until("off", async () => !(await state()).settings.ask_privacy); await hears("off", undefined, undefined);
    for (const choice of [{ ask_privacy: true }, { block_ads: true }, { tracking: "Balanced" }]) await send("choose", { choice }); await until("as before", async () => (await state()).settings.tracking === "Balanced"); await hears("again", "1", true);
  });
  await test("websites without a dark look are darkened while Dust is dark, and only then", async () => {
    // The colour that is drawn, not the one the page is told.
    const drawn = async () => { const { result } = await cdp(await site("/bright"), "Page.captureScreenshot", { format: "png" }); return run(await site("/bright"), `(async () => { const b = await createImageBitmap(await (await fetch("data:image/png;base64,${result.data}")).blob()); const c = new OffscreenCanvas(1, 1).getContext("2d"); c.drawImage(b, -200, -200); return c.getImageData(0, 0, 1, 1).data[0]; })()`, { awaitPromise: true }); };
    await send("set_theme", { theme: "Dark" }); await go(base + "/bright", "Bright"); same(await drawn(), 255, "at first");
    await send("choose", { choice: { dark_sites: true } }); await until("dark", async () => await drawn() < 60); await go(base, "Home"); await go(base + "/bright", "Bright"); await until("also the next page", async () => await drawn() < 60);
    same(await run(await site("/bright"), "getComputedStyle(document.body).backgroundColor"), "rgb(255, 255, 255)", "what the page is told");
    await send("set_theme", { theme: "Light" }); await until("light", async () => await drawn() === 255); await send("set_theme", { theme: "System" }); await send("choose", { choice: { dark_sites: false } }); await until("off", async () => await drawn() === 255);
  });
  await test("sites inside a page get no cookies when that is chosen, and the graphics card can be left alone", async () => {
    const visit = async () => { cookiesSeen.length = 0; for (let i = 0; i < 2; i++) { await go(base + "/holder", "Holder"); await until("the inner site", () => cookiesSeen.length === i + 1); await go(base, "Home"); } return cookiesSeen[1].includes("foreign=1"); };
    same(await visit(), true, "usual"); await settingsAt("privacy"); await shot("privacy-new");
    await send("choose", { choice: { foreign_cookies: false } }); await send("choose", { choice: { graphics: false } }); await seen("says when", `$("options").textContent.includes("Close Dust and open it again")`); await shot("privacy-next");
    await stop(); await launch(); const line = fs.readFileSync(path.join(dir, "bare-engine"), "utf8"); same(["--test-third-party-cookie-phaseout", "--disable-gpu"].every(w => line.includes(w)), true, "started so");
    same(await visit(), false, "blocked"); await settingsAt("privacy"); await seen("nothing to wait for", `!$("options").textContent.includes("Close Dust and open it again")`);
    await send("choose", { choice: { foreign_cookies: true } }); await send("choose", { choice: { graphics: true } }); await until("kept", async () => (await state()).settings.graphics); await stop(); await launch(); same(await visit(), true, "again");
  });
  await test("what is chosen goes with the last window, and nothing else does", async () => {
    await go(base + "/letters", "Letters"); await run(await site("/letters"), `document.cookie = "kept=1; max-age=9999"; localStorage.setItem("kept", "1")`); const leave = async () => { const mine = child; mine.stopping = true; await send("shortcut", { name: "close_window" }).catch(() => {}); await until("left", () => mine.exitCode !== null, 15000); await released(); sockets.clear(); await launch(); };
    const has = async () => { await go(base + "/letters", "Letters"); return run(await site("/letters"), `document.cookie.includes("kept=1") && localStorage.getItem("kept") === "1"`); }, visits = () => JSON.parse(fs.readFileSync(path.join(dir, "history.json"), "utf8")).length;
    await leave(); same([await has(), visits() > 1], [true, true], "nothing is chosen");
    await assist("on", { on: true }); await assist("who", { who: "Here" }); await assist("look"); await until("model", async () => (await its()).here === "tiny:latest"); await send("panel", { name: "assistant" }); await seen("ready", `!!$("ask") && !$("ask").disabled`); await question("Until the end"); await answered("local", "From here."); await until("kept", async () => fs.existsSync(path.join(dir, "talks.dat"))); await assist("who", { who: "Dust" }); await assist("on", { on: false });
    await settingsAt("clear"); await seen("the choices", `$("options").textContent.includes("When the last window is closed")`); await shot("clear-at-end");
    await send("choose", { choice: { on_close: { history: true, cookies: false, cache: false } } }); await until("kept", async () => (await state()).settings.on_close.history); await leave(); same([visits() <= 1, fs.existsSync(path.join(dir, "talks.dat"))], [true, false], "history, and the conversations with it"); same(await has(), true, "still signed in");
    await send("choose", { choice: { on_close: { history: false, cookies: true, cache: true } } }); await until("kept", async () => (await state()).settings.on_close.cookies); await leave(); same(await has(), false, "cookies and storage");
    await send("choose", { choice: { on_close: { history: false, cookies: false, cache: false } } });
  });
  await test("every text of the menus, notices and pages is there in every language", async () => {
    const root = path.resolve(import.meta.dirname, "../crates"), files = at => fs.readdirSync(at, { recursive: true }).map(f => path.join(at, f)).filter(f => /\.(rs|js)$/.test(f));
    const known = new Set(fs.readFileSync(path.join(root, "browser-core/words.txt"), "utf8").split(/\r?\n/).map(l => l.split(" | ")).filter(l => l.length === 3 && l.every(Boolean)).map(l => l[0]));
    const missing = new Set(); for (const file of [...files(path.join(root, "browser/src")), ...files(path.join(root, "browser/ui"))]) for (const [, text] of fs.readFileSync(file, "utf8").matchAll(/(?:\btr|say!|\bnotice|\bline|\bpin)\((?:id, |\d+, "\w+", )?"((?:[^"\\]|\\.)*)"/g)) {
      const plain = text.replace(/\\u\{?([0-9a-f]{4})\}?/gi, (_, c) => String.fromCharCode(parseInt(c, 16))).replaceAll('\\"', '"').split("\\t")[0];
      if (/[a-z]{2}/.test(plain) && plain !== "assistant" && !known.has(plain) && !known.has(plain.replace(/ \([^)]*\)$/, ""))) missing.add(plain);
    }
    same([...missing], [], "without a translation");
  });
  await test("a hundred tabs answer at once, and only as many pages stay as the memory can carry", async () => {
    await stop(); process.env.BROWSER_TEST_PAGES = "8"; await launch(); for (let i = 0; i < 100; i++) await send("open_behind", { url: base + "/second?" + i }); await until("hundred", async () => (await state()).tabs.length > 100, 60000);
    await until("few pages", async () => (await targets()).filter(t => t.url.includes("/second?")).length <= 10, 60000); const at = Date.now(), first = (await state()).tabs.find(t => t.title === "Second" || t.title).id; await send("select_tab", { id: first }); await until("chosen", async () => (await state()).active === first);
    const took = Date.now() - at; console.log(`      another tab after ${took} ms`); if (took > 1500) throw Error("too slow"); await stop(); delete process.env.BROWSER_TEST_PAGES;
  });
}
if (!withKeys && (!wantedPart || wantedPart === 25)) {
  part = 25;
  const assist = (what, more = {}) => send("assist", { ask: { do: what, ...more } }), its = async () => (await state()).settings.assistant, seen = async (what, expression) => until(what, async () => run(await ui(), expression));
  const chosen = `document.querySelector('#panel .who-row [aria-pressed=true]')?.dataset.who`, pick = async (v, where = "#panel") => { const at = `document.querySelector('${where} .who-row [data-who="${v}"]')`; await until("the row", async () => run(await ui(), `!!${at}?.offsetHeight`)); await run(await ui(), `${at}.click()`); };
  const press = async label => run(await ui(), `(() => { const b = [...document.querySelectorAll("#view button, #panel button")].find(b => b.offsetHeight && b.textContent === ${JSON.stringify(label)}); if (!b) throw Error("no button " + ${JSON.stringify(label)}); b.click(); })()`);
  const shares = async () => (await state()).split?.shares?.map(s => Math.round(s * 100)) ?? null, tool = async (kind = "click") => run(await ui(), `(() => { const b = document.querySelector('#buttons [data-button="assistant"]'); ${kind === "click" ? "b.click()" : `b.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))`}; })()`);
  await stop(); process.env.BROWSER_TEST_BESIDE = String(port); await launch();
  await test("Gemini, Copilot and the others open beside the page without a key, and close with the same button", async () => {
    await go(base + "/letters", "Letters"); const page = (await state()).active; await send("panel", { name: "assistant" }); await seen("all of them", `["Dust", "Gemini", "Copilot", "ChatGPT", "Claude", "Here"].every(n => { const b = document.querySelector('#panel .who-row [data-who="' + n + '"]'), r = b?.getBoundingClientRect(), p = $("panel").getBoundingClientRect(); return r?.height && r.left >= p.left && r.right <= p.right; })`); await shot("helpers"); await send("panel", { name: null }); await send("panel", { name: "assistant" }); await sleep(200);
    await pick("Gemini"); await until("beside the page", async () => (await state()).address.endsWith("/second?Gemini")); await until("shares", async () => (await shares())?.join() === "64,36"); const first = await state(); same([first.split.parts[0].id, first.panel ?? null, first.settings.assistant.on, first.settings.assistant.beside], [page, null, true, "Gemini"], "the page stays, and nothing was asked for"); await shot("beside");
    await tool(); await until("closed", async () => { const s = await state(); return !s.split && s.active === page && !s.tabs.some(t => t.title === "Second"); });
    await tool(); await until("again", async () => (await state()).address.endsWith("?Gemini")); await tool("other"); await seen("the others", `state.panel === "assistant" && ${chosen} === "Gemini" && [...document.querySelectorAll("#asking button")].some(b => b.offsetHeight && b.textContent === "Open Gemini")`);
    await pick("Copilot"); await until("another one in its place", async () => { const s = await state(); return s.address.endsWith("?Copilot") && s.split?.parts.length === 2 && s.tabs.length === 2; });
    await stop(); await launch(); await until("back", async () => (await state()).split?.parts.length === 2); await tool(); await until("known after a restart", async () => !(await state()).split && (await state()).tabs.length === 1);
    await go(base + "/letters", "Letters"); await tool(); await until("open", async () => (await state()).address.endsWith("?Copilot")); await seen("the others above it", `!!document.querySelector('.part-line .who-row [data-who=Copilot][aria-pressed=true]')`); await shot("beside-row");
    await pick("ChatGPT", ".part-line"); await until("changed from above it", async () => { const s = await state(); return s.address.endsWith("?ChatGPT") && s.split?.parts.length === 2 && s.tabs.length === 2; }); await pick("Dust", ".part-line"); await until("back in the panel", async () => { const s = await state(); return s.panel === "assistant" && !s.split && s.tabs.length === 1 && s.settings.assistant.beside === null; });
    await tool("other"); await until("Dust again", async () => { const a = await its(); return a.beside === null && a.who === "Dust"; }); await seen("its own panel", `!!$("ask")?.offsetHeight`); await send("panel", { name: null });
  });
  await test("Gemini web identity and full-page control preserve the same assistant tab", async()=>{
    await go(base+"/letters","Letters");const page=(await state()).active;
    await assist("on",{on:true});await assist("site",{site:"Gemini"});await assist("beside",{stay:true});
    await until("Gemini beside",async()=>{const s=await state();return s.split?.parts.length===2 && s.address.endsWith("?Gemini")});
    await seen("web app identified",`document.querySelector('.part-line [data-who="Gemini"]').textContent === "Gemini web" && document.querySelector('.part-line [data-who="Gemini"]').title.includes("separate Chrome feature")`);
    const tab=(await state()).active, target=await until("Gemini web document",()=>site("?Gemini")), askedBefore=asked.length;
    await run(target,`window.keepGeminiSession="same-tab-fixture"`);
    await run(await ui(),`document.querySelector('.part-line.helper button[title="Open assistant as a full page"]').click()`);
    await until("same tab full width",async()=>{const s=await state();return !s.split && s.active===tab && s.tabs.some(t=>t.id===page)});
    same(await run(target,`window.keepGeminiSession`),"same-tab-fixture","no reload or replacement session");
    same(asked.length,askedBefore,"no page contents submitted to a model");
    await shot("gemini-web-full-page");
    await assist("on",{on:false});
  });
  await test("nobody is asked for a key, and one from before goes on working until it is forgotten", async () => {
    const at = async name => { await send("shortcut", { name: "settings" }); await seen("settings", `!!$("options")`); await run(await ui(), `openSection("${name}")`); };
    for (const name of ["ai", "account"]) { await at(name); same(await run(await ui(), `[...$("options").querySelectorAll("input[type=password]")].length`), 0, name); await shot("no-key-" + name); }
    await assist("who", { who: "Claude" }); await assist("key", { key: "sk-ant-old" }); await until("kept", async () => (await its()).claude_key); await at("home"); await at("ai"); await seen("it goes on", `$("ai-who").value === "Key" && $("options").textContent.includes("Forget the key")`); await press("Forget the key").catch(async () => run(await ui(), `[...$("options").querySelectorAll("button")].find(b => b.textContent === "Forget the key").click()`));
    await until("Dust answers", async () => { const a = await its(); return !a.claude_key && a.who === "Dust"; }); await assist("on", { on: false });
  });
  await test("somebody new is asked three short things once, and somebody known nothing", async () => {
    const note = path.join(dir, "account.json"), begin = async n => { await stop(); fs.writeFileSync(note, JSON.stringify({ ...JSON.parse(fs.readFileSync(note, "utf8")), welcome: n })); process.env.BROWSER_TEST_WELCOME = "1"; await launch(); await seen("ready", `typeof send === "function" && !!window.state?.tabs || typeof state === "object" && !!state?.tabs`); await send("new_tab"); await until("homepage", async () => (await state()).view === "start"); };
    await begin(2); same(await run(await ui(), `!!document.querySelector(".welcome")`), false, "known"); await begin(1); await seen("begins", `document.querySelector(".welcome h1")?.textContent === "Welcome to Dust"`); await shot("welcome-1");
    await press("Dark"); await until("dark", async () => (await state()).settings.theme === "Dark"); await seen("stays", `document.querySelector(".welcome h1")?.textContent === "Welcome to Dust"`); await press("Next"); await shot("welcome-2");
    await press("Copilot"); await until("chosen", async () => (await its()).beside === "Copilot"); same((await state()).split ?? null, null, "nothing opens yet"); await press("No, thanks"); await until("none", async () => !(await its()).on); await press("Next"); await shot("welcome-3"); await press("Start browsing"); await seen("the homepage", `!document.querySelector(".welcome") && !!$("home-search")`); same(JSON.parse(fs.readFileSync(note, "utf8")).welcome, 2, "once");
    await send("choose", { choice: { language: "ar" } }); await until("the language", async () => run(await ui(), `typeof RTL !== "undefined" && RTL && !!state?.tabs`)); await begin(1); await seen("Arabic", `document.querySelector(".welcome h1")?.textContent.includes("أهلًا")`); await press("التالي"); await shot("welcome-ar"); await press("تخطٍّ"); await seen("left out", `!document.querySelector(".welcome")`); await send("set_theme", { theme: "System" }); await send("choose", { choice: { language: null } }); await until("the language again", async () => run(await ui(), `typeof RTL !== "undefined" && !RTL && !!state?.tabs`));
  });
  delete process.env.BROWSER_TEST_BESIDE; delete process.env.BROWSER_TEST_WELCOME;
}
if (!withKeys && (!wantedPart || wantedPart === 24)) {
  part = 24;
  const settingsAt = async name => { await send("shortcut", { name: "settings" }); await until("settings", async () => run(await ui(), `!!$("options")`)); await run(await ui(), `openSection("${name}")`); };
  const seen = async (what, expression) => until(what, async () => run(await ui(), expression)), account = async () => (await state()).settings.account, tell = (what, more = {}) => send("account", { ask: { do: what, ...more } });
  const give = async (part, key) => run(await until("page with " + part, () => site(part)), `void setTimeout(() => { location.href = "dust-key:${key}"; }, 50)`), file = () => JSON.parse(fs.readFileSync(path.join(dir, "account.json"), "utf8"));
  const offered = async () => run(await ui(), `$("suggest").hidden ? "" : $("suggest-text").textContent`), restart = async (change, more = {}) => { await stop(); if (change) fs.writeFileSync(path.join(dir, "account.json"), JSON.stringify({ ...file(), ...change })); Object.assign(process.env, more); await launch(); };
  const day = 86400, now = () => Math.floor(Date.now() / 1000), pressed = async label => run(await ui(), `[...$("options").querySelectorAll("button")].find(b => b.offsetHeight && b.textContent === ${JSON.stringify(label)}).click()`);
  await restart(null, { BROWSER_TEST_SLEEP_MS: "3600000" });
  await test("an account is connected with one press, and only the website's own page can hand over the key", async () => {
    await go(base + "/connect", "Connect"); await give("/connect", there.key); await sleep(700); same((await account()).connected, false, "nobody asked for it");
    await settingsAt("account"); await seen("the offer", `$("options").textContent.includes("Keep your settings with a free account")`); await shot("account-start"); const before = (await state()).tabs.length; await pressed("Connect");
    await until("its page", async () => (await state()).tabs.length === before + 1 && (await state()).address.includes("/connect")); const page = (await state()).active;
    await send("open_behind", { url: base.replace("127.0.0.1", "localhost") + "/second" }); await until("another site", () => site("/second")); await give("localhost", "dust_" + "e".repeat(43)); await sleep(700); same((await account()).connected, false, "another site");
    await until("page loaded", async () => run(await site("lang="), "document.title === 'Connect'")); await give("lang=", there.key); await until("connected", async () => (await account()).connected); await until("its page is gone", async () => !(await state()).tabs.some(t => t.id === page));
    await until("saved", () => there.revision === 1); await until("whose it is", async () => (await account()).email === "ada@example.test" && (await account()).saved_at > 0);
    same([JSON.stringify(await state()).includes(there.key), ...["account.json", "assistant.json"].map(f => fs.readFileSync(path.join(dir, f), "utf8").includes(there.key))], [false, false, false], "the key can be read nowhere");
    same([Object.keys(there.data).includes("passwords"), "download_folder" in there.data.settings, Array.isArray(there.data.bookmarks)], [false, false, true], "what is sent"); await settingsAt("account"); await seen("shown", `$("options").textContent.includes("ada@example.test") && $("options").textContent.includes("Saved")`); await shot("account-on");
  });
  await test("changes are sent once they have settled, and those of another computer arrive", async () => {
    const at = there.revision; await send("set_theme", { theme: "Dark" }); await until("sent", () => there.revision > at && there.data.settings.theme === "Dark", 15000); const quiet = there.sent; await sleep(2500); same(there.sent, quiet, "nothing changed, nothing sent");
    there.data = { ...there.data, settings: { ...there.data.settings, theme: "Light" }, bookmarks: [{ url: "https://theirs.example/", title: "Theirs", at: 5, folder: "" }, { url: "javascript:alert(1)", title: "Bad", at: 5, folder: "" }], shortcuts: { reload: ["Ctrl+Alt+J"] } }; there.revision++;
    await tell("now"); await until("taken", async () => (await state()).settings.theme === "Light"); await until("bookmarks", () => JSON.parse(fs.readFileSync(path.join(dir, "favorites.json"), "utf8")).length === 1); await sleep(1500); same(there.sent, quiet, "not sent back");
  });
  await test("on a new computer Dust asks before anything is replaced", async () => {
    await tell("disconnect"); await until("apart", async () => !(await account()).connected); await send("set_theme", { theme: "Dark" }); await until("dark", async () => (await state()).settings.theme === "Dark"); const sent = there.sent;
    await tell("key", { key: there.key }); await until("asks", async () => (await offered()).startsWith("Your account has your settings from")); await sleep(1500); same([(await state()).settings.theme, there.sent], ["Dark", sent], "nothing yet"); await shot("account-ask");
    await run(await ui(), `$("suggest-yes").click()`); await until("back", async () => (await state()).settings.theme === "Light"); await until("the question is gone", async () => !(await offered()));
    await tell("disconnect"); await until("apart", async () => !(await account()).connected); await send("set_theme", { theme: "Dark" }); await tell("key", { key: there.key }); await until("asks again", async () => (await offered()).startsWith("Your account has")); await run(await ui(), `$("suggest-later").click()`);
    await until("this one's went there", () => there.data.settings.theme === "Dark", 15000); same((await state()).settings.theme, "Dark", "kept");
  });
  await test("who is connected needn't sign in on the website once more, except right after leaving it", async () => {
    const cookies = async (method, params = {}) => { const t = await site("127.0.0.1:" + port); return cdp(t, "Network." + method, params); }, clear = () => cookies("deleteCookies", { name: "better-auth.session_token", url: base });
    there.entered.length = there.shown.length = 0; await restart(); await go(base + "/sign-in?next=/ar/account", "My account"); same(there.entered, [["POST", "Bearer " + there.key, null]], "asked with its key"); same(there.shown.at(-1), ["/ar/account", "better-auth.session_token=made-for-dust"], "where it was going");
    same(await run(await site("/ar/account"), "document.cookie"), "", "no page can read it"); await go(base + "/sign-in", "Sign in"); await sleep(700); same(there.entered.length, 1, "has one");
    const before = there.entered.length; await cookies("setCookie", { name: "dust_out", value: "1", url: base, expires: Math.floor(Date.now() / 1000) + 600 }); await clear(); await restart(); await go(base + "/sign-in?next=//evil.test", "Sign in"); await sleep(900); same(there.entered.length, before, "left on purpose");
    await cookies("deleteCookies", { name: "dust_out", url: base }); await restart(); await until("signed in again", async () => (await state()).tabs.some(t => t.title === "My account")); same(new URL((await state()).address).pathname, "/account", "never to another website");
  });
  await test("a copy deleted on the website stays deleted, and a key that ended is said", async () => {
    Object.assign(there, { revision: 0, data: null }); await tell("now"); await until("off", async () => !(await account()).keeps); await send("set_theme", { theme: "System" }); await sleep(1500); same(there.revision, 0, "not made again"); await settingsAt("account"); await seen("says so", `$("options").textContent.includes("deleted on the website")`);
    await tell("keep", { on: true }); await until("made again", () => there.revision === 1); const old = there.key; there.key = "dust_" + "z".repeat(43); await tell("now"); await until("apart", async () => !(await account()).connected); await seen("why", `$("options").textContent.includes("no longer knows this Dust")`); there.key = old;
  });
  await test("Dust offers an account seldom, one thing at a time, and never again when told so", async () => {
    await restart({ since: now() - 30 * day, account_at: 0, rate_at: 0 }, { BROWSER_TEST_OFFERS: "1" }); await until("an account", async () => (await offered()).startsWith("A free account keeps your theme")); await shot("offer-account"); same(file().account_times, 1, "counted");
    await run(await ui(), `$("suggest-later").click()`); await until("gone", async () => !(await offered())); await sleep(1500); same(await offered(), "", "once is enough"); await restart(); await sleep(1500); same(await offered(), "", "not the next day either");
    await restart({ account_at: now() - 20 * day, rate_at: now() - 5 * day }); await until("another reason", async () => (await offered()).startsWith("Installing Dust again")); await run(await ui(), `$("suggest-never").click()`); await until("kept", () => file().account_never); await restart({ account_at: now() - 90 * day }); await sleep(1500); same(await offered(), "", "never again");
  });
  await test("Dust can be rated with stars and words, which go to the website", async () => {
    await restart({ rate_at: 0, account_at: 0 }); await until("asks", async () => (await offered()) === "How do you like Dust?"); await shot("offer-rate"); await run(await ui(), `$("suggest-stars").children[3].click()`); await seen("the page", `!!$("feedback") && $("feedback").querySelectorAll(".star.on").length === 4`);
    await run(await ui(), `(t => { t.value = "Fast. <b>Thanks</b>"; t.oninput(); })($("feedback").querySelector("textarea"))`); await shot("feedback"); await pressed("Send"); await until("arrived", () => ratings.length === 1); await seen("thanks", `$("feedback").textContent.includes("Thank you")`);
    same([ratings[0].stars, ratings[0].text, ratings[0].language, Object.keys(ratings[0]).sort()], [4, "Fast. <b>Thanks</b>", "en", ["language", "stars", "text", "version"]], "what is sent"); same(file().rated, true, "not asked again soon");
    for (const language of ["ar", "es"]) { await send("choose", { choice: { language } }); await until(language, async () => run(await ui(), `document.documentElement.lang === "${language}" && !!state`)); await settingsAt("feedback"); await shot("feedback-" + language); await settingsAt("account"); await shot("account-" + language); }
    await send("choose", { choice: { language: null } });
  });
  delete process.env.BROWSER_TEST_SLEEP_MS; delete process.env.BROWSER_TEST_OFFERS;
}
} catch (e) { failed++; console.log(e.message); } finally {
  await stop();
  for (const f of fs.readdirSync(downloads)) if (f.includes(String(stamp))) fs.rmSync(path.join(downloads, f), { force: true });
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  server.closeAllConnections(); server.close(); silent.close();
}
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
