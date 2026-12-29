// Builds Dust for the Mac: dist/mac/Dust.app, with Chromium in it.
// Usage: node shipping/mac.mjs [--release] [--installer] [--experiment] [--check] [--out=dist/mac]
//   --release      as people would get it; without this, a build that the tests can look into
//   --installer    also makes Dust-mac.dmg beside the app: people open it and drag Dust to their Applications
//   --experiment   the trial of Chrome's own style of page instead, see crates/dust-mac/src/experiment.rs
//   --check        only looks at what this script itself makes, which works on every system
//   DUST_ENGINE    where Chromium is kept between builds, usually target/engine
// It needs a Mac with Xcode's command line tools, Rust, CMake and Ninja. The app is signed for the Mac that built it, which is no
// signature of a known developer: others have to allow it by hand. It sends nothing anywhere.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { pipeline } from "node:stream/promises";

const option = (name, usual = "") => process.argv.find(a => a.startsWith(`--${name}=`))?.slice(name.length + 3) ?? usual, has = name => process.argv.includes(`--${name}`);
const root = path.join(import.meta.dirname, ".."), stop = text => { console.error(text); process.exit(1); };
const read = file => fs.readFileSync(path.join(root, file), "utf8");
const run = (program, args, more = {}) => execFileSync(program, args, { cwd: root, stdio: "inherit", ...more });

// The very Chromium that crates/dust-view was written for. Another one has another hash, and is never used.
const ENGINE = { version: "158.0.7", name: "cef_binary_158.0.7+g8900448+chromium-158.0.8127.108_macosarm64_minimal", sha1: "065a3f6ef3b792f634a000043e66904435a40b9f", sha256: "45a375d112040bd5b1aa38df1dedb6152b5bc44fd5cf5ee5fca85a3050aa7647" };
const FRAMEWORK = "Chromium Embedded Framework.framework";
// The names that Chromium looks for, each for one kind of its work.
const HELPERS = ["Helper", "Helper (GPU)", "Helper (Renderer)", "Helper (Plugin)", "Helper (Alerts)"];

const experiment = has("experiment"), title = experiment ? "Dust Experiment" : "Dust", id = experiment ? "io.github.24kjoe.experiment" : "io.github.24kjoe.dust";
const version = /^version = "(.+)"/m.exec(read("crates/dust-mac/Cargo.toml"))[1];

const escape = text => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const plist = value => value === true ? "<true/>" : value === false ? "<false/>" : typeof value === "string" ? `<string>${escape(value)}</string>`
  : Array.isArray(value) ? `<array>${value.map(plist).join("")}</array>` : `<dict>${Object.entries(value).map(([k, v]) => `<key>${escape(k)}</key>${plist(v)}`).join("\n")}</dict>`;

/// What the Mac has to know about a program. The helpers have no window and no place in the Dock.
function info(name, helper) {
  return `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">${plist({
    CFBundleName: name, CFBundleDisplayName: name, CFBundleExecutable: name,
    // Every kind of helper has the same name for the Mac, apart from what is in brackets.
    CFBundleIdentifier: helper ? `${id}.helper${(/\((\w+)\)/.exec(name)?.[1] ?? "").toLowerCase().replace(/^(?=.)/, ".")}` : id,
    CFBundleVersion: version, CFBundleShortVersionString: version, CFBundleInfoDictionaryVersion: "6.0", CFBundleDevelopmentRegion: "en", CFBundlePackageType: "APPL",
    LSMinimumSystemVersion: "13.0", LSEnvironment: { MallocNanoZone: "0" }, LSFileQuarantineEnabled: true, NSSupportsAutomaticGraphicsSwitching: true, NSHighResolutionCapable: true,
    ...(helper ? { LSUIElement: "1" } : { CFBundleIconFile: "dust.icns", LSApplicationCategoryType: "public.app-category.productivity" }),
  })}</plist>\n`;
}

/// The Mac's kind of icon, from the largest picture of the Windows one.
function icon() {
  const ico = fs.readFileSync(path.join(root, "crates/browser/assets/dust.ico"));
  for (let i = 0; i < ico.readUInt16LE(4); i++) {
    const at = 6 + 16 * i, from = ico.readUInt32LE(at + 12), picture = ico.subarray(from, from + ico.readUInt32LE(at + 8));
    if (ico[at] !== 0 || picture.toString("latin1", 1, 4) !== "PNG") continue;
    const head = Buffer.alloc(16);
    head.write("icns", 0, "latin1"), head.writeUInt32BE(picture.length + 16, 4), head.write("ic08", 8, "latin1"), head.writeUInt32BE(picture.length + 8, 12);
    return Buffer.concat([head, picture]);
  }
  return stop("dust.ico has no picture of 256 pixels.");
}

function check() {
  const problems = [], expect = (what, good) => { if (!good) problems.push(what); };
  const crate = /cef = \{ version = "=([\d.]+)"/.exec(read("crates/dust-view/Cargo.toml"))?.[1], locked = /name = "cef-dll-sys"\r?\nversion = "([^"]+)"/.exec(read("Cargo.lock"))?.[1];
  expect(`the crate cef ${crate} belongs to Cargo.lock's ${locked}`, crate && locked?.startsWith(`${crate}+`));
  expect(`the engine ${ENGINE.version} belongs to Cargo.lock's ${locked}`, locked?.endsWith(`+${ENGINE.version}`));
  expect("the engine's hashes are complete", /^[0-9a-f]{40}$/.test(ENGINE.sha1) && /^[0-9a-f]{64}$/.test(ENGINE.sha256) && ENGINE.name.includes(`_${ENGINE.version}+`));
  expect("the Mac and Windows have the same version", version === /^version = "(.+)"/m.exec(read("crates/browser/Cargo.toml"))[1]);
  const helpers = HELPERS.map(h => info(`${title} ${h}`, true)), main = info(title, false);
  expect("every program has its own identifier", new Set([main, ...helpers].map(text => /<key>CFBundleIdentifier<\/key><string>([\w.]+)<\/string>/.exec(text)?.[1])).size === 6);
  expect("only helpers are hidden", helpers.every(text => text.includes("<key>LSUIElement</key><string>1</string>")) && !main.includes("LSUIElement"));
  expect("texts are escaped", plist({ "a&b": "<c>" }) === "<dict><key>a&amp;b</key><string>&lt;c&gt;</string></dict>");
  const icns = icon();
  expect("the icon is whole", icns.toString("latin1", 0, 4) === "icns" && icns.readUInt32BE(4) === icns.length && icns.readUInt32BE(12) === icns.length - 8);
  if (problems.length) stop(`Not so: ${problems.join("; ")}.`);
  console.log("What shipping/mac.mjs makes is in order.");
}

/// Chromium, in the folder where the crate cef-dll-sys looks for it.
async function engine() {
  const kept = path.resolve(root, process.env.DUST_ENGINE ?? "target/engine"), home = path.join(kept, ENGINE.version), ready = path.join(home, "cef_macos_aarch64"), about = path.join(ready, "archive.json");
  if (fs.existsSync(about) && JSON.parse(fs.readFileSync(about, "utf8")).sha1 === ENGINE.sha1) return { kept, ready };
  fs.mkdirSync(home, { recursive: true });
  const file = `${ENGINE.name}.tar.bz2`, archive = path.join(home, file);
  console.log(`Downloading Chromium (${ENGINE.version}), about 140 MB.`);
  const answer = await fetch(`https://cef-builds.spotifycdn.com/${encodeURIComponent(file)}`);
  if (!answer.ok) stop(`Chromium could not be downloaded: ${answer.status}.`);
  await pipeline(answer.body, fs.createWriteStream(archive));
  const hash = createHash("sha256");
  await pipeline(fs.createReadStream(archive), hash);
  const found = hash.digest("hex");
  if (found !== ENGINE.sha256) { fs.rmSync(archive); stop(`This is not the Chromium that Dust was made for: ${found}.`); }
  run("tar", ["-xjf", archive, "-C", home]);
  const unpacked = path.join(home, ENGINE.name);
  // Only what an earlier, unfinished run of this left.
  fs.rmSync(ready, { recursive: true, force: true });
  fs.renameSync(path.join(unpacked, "Release"), ready);
  for (const name of ["CMakeLists.txt", "cmake", "include", "libcef_dll", "CREDITS.html"]) fs.renameSync(path.join(unpacked, name), path.join(ready, name));
  fs.rmSync(unpacked, { recursive: true }), fs.rmSync(archive);
  fs.writeFileSync(about, JSON.stringify({ type: "minimal", name: file, sha1: ENGINE.sha1 }));
  return { kept, ready };
}

const sign = what => run("codesign", ["--force", "--sign", "-", "--timestamp=none", what]);

function program(folder, name, built, helper) {
  const inside = path.join(folder, `${name}.app`, "Contents");
  fs.mkdirSync(path.join(inside, "MacOS"), { recursive: true });
  fs.writeFileSync(path.join(inside, "Info.plist"), info(name, helper));
  fs.copyFileSync(built, path.join(inside, "MacOS", name));
  fs.chmodSync(path.join(inside, "MacOS", name), 0o755);
  return inside;
}

check();
if (has("check")) process.exit(0);
if (process.platform !== "darwin" || process.arch !== "arm64") stop("Dust for the Mac is built on a Mac with an Apple chip.");
const { kept, ready } = await engine(), profile = has("release") ? "release" : "debug", target = path.resolve(root, process.env.CARGO_TARGET_DIR ?? "target");
run("cargo", ["build", "--locked", "-p", "dust-mac", ...(has("release") ? ["--release"] : []), ...(experiment ? ["--features", "experiment"] : [])], { env: { ...process.env, CEF_PATH: kept, MACOSX_DEPLOYMENT_TARGET: "13.0" } });
const out = path.resolve(root, option("out", "dist/mac")), app = path.join(out, `${title}.app`), built = name => path.join(target, profile, name);
fs.rmSync(app, { recursive: true, force: true });
const inside = program(out, title, built(experiment ? "dust-mac-experiment" : "dust-mac"), false), frameworks = path.join(inside, "Frameworks");
fs.mkdirSync(path.join(inside, "Resources")), fs.mkdirSync(frameworks);
fs.writeFileSync(path.join(inside, "Resources", "dust.icns"), icon());
fs.copyFileSync(path.join(ready, "CREDITS.html"), path.join(inside, "Resources", "CREDITS.html"));
run("cp", ["-R", path.join(ready, FRAMEWORK), frameworks]);
for (const helper of HELPERS) program(frameworks, `${title} ${helper}`, built("dust-mac-helper"), true);
// From the inside out: each signature covers those within.
const libraries = path.join(frameworks, FRAMEWORK, "Libraries");
for (const name of fs.readdirSync(libraries).filter(n => n.endsWith(".dylib"))) sign(path.join(libraries, name));
sign(path.join(frameworks, FRAMEWORK));
for (const helper of HELPERS) sign(path.join(frameworks, `${title} ${helper}.app`));
sign(app);
run("codesign", ["--verify", "--deep", "--strict", app]);
console.log(`\n${app}\nVersion ${version}, ${profile}. It has no signature of a known developer.`);
if (has("installer")) {
  const box = path.join(out, "installer"), image = path.join(out, "Dust-mac.dmg");
  fs.rmSync(box, { recursive: true, force: true });
  fs.mkdirSync(box);
  run("cp", ["-R", app, box]);
  fs.symlinkSync("/Applications", path.join(box, "Applications"));
  const make = () => run("hdiutil", ["create", "-volname", "Dust", "-srcfolder", box, "-fs", "HFS+", "-format", "UDZO", "-ov", image]);
  // The Mac's own search sometimes looks into the new disk at the wrong moment, and then this says that it is busy.
  for (let tries = 1; ; tries++) try { make(); break; } catch (e) { if (tries === 3) throw e; await new Promise(r => setTimeout(r, 5000)); }
  fs.rmSync(box, { recursive: true });
  run("hdiutil", ["verify", "-quiet", image]);
  console.log(image);
}
