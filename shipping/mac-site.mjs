// Tells the website about the Mac's installer, once that is published at GitHub.
// Usage: node shipping/mac-site.mjs --version=0.15.2 [--test] [--site=dust-browser-web]
// It fetches the published file as anybody would, and compares it with --file=…/Dust-mac.dmg when that is given.
// It publishes nothing: that happens when you deploy the website. To take the Mac's download away: --none
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const option = name => process.argv.find(a => a.startsWith(`--${name}=`))?.slice(name.length + 3), has = name => process.argv.includes(`--${name}`);
const stop = text => { console.error(text); process.exit(1); };
const root = path.join(import.meta.dirname, ".."), listed = path.join(path.resolve(root, option("site") ?? "dust-browser-web"), "src", "lib", "mac-release.json");
if (has("none")) { fs.writeFileSync(listed, "null\n"); console.log("The website speaks of Windows only."); process.exit(0); }

const version = option("version") ?? "", name = "Dust-mac.dmg", sha = bytes => createHash("sha256").update(bytes).digest("hex");
if (!/^\d+\.\d+\.\d+$/.test(version)) stop("Say which version, as in --version=0.15.2");
// The tag must not read as a version of its own: Dust on Windows looks through the same releases.
const url = `https://github.com/24kJoe/Dust-Browser/releases/download/mac-v${version}/${name}`;
const answer = await fetch(url);
if (!answer.ok) stop(`Nobody can download it yet (${answer.status}): ${url}`);
const bytes = Buffer.from(await answer.arrayBuffer());
// Every disk image of this kind ends with 512 bytes that begin with "koly".
if (bytes.length < 50_000_000 || bytes.subarray(-512, -508).toString() !== "koly") stop("What is published there is not a whole disk image.");
if (option("file") && sha(fs.readFileSync(option("file"))) !== sha(bytes)) stop("What is published there is another file than yours.");
const publishedAt = new Date(answer.headers.get("last-modified") ?? Date.now()).toISOString();
fs.writeFileSync(listed, JSON.stringify({ version, test: has("test"), publishedAt, name, url, size: bytes.length, sha256: sha(bytes) }, null, 1) + "\n");
console.log(`The website offers Dust ${version} for the Mac now. Deploy it to publish that.`);
