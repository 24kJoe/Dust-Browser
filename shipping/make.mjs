// Builds a release: the installer, signed when there is a certificate, and the two files that let an installed Dust trust it.
// Usage: node shipping/make.mjs [--notes=notes.txt] [--target=x86_64-pc-windows-msvc] [--toolchain=stable] [--built] [--out=dist]
//   --built      takes what is in the target folder instead of building
//   DUST_SIGN    the command that signs one file with Authenticode, with {file} for its path, for example
//                signtool sign /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 /dlib Azure.CodeSigning.Dlib.dll /dmdf signing.json {file}
// It sends nothing anywhere. The last lines say what to put into the release on GitHub.
import { execFileSync, execSync } from "node:child_process";
import { createHash, createPublicKey, sign, verify } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const option = (name, usual = "") => process.argv.find(a => a.startsWith(`--${name}=`))?.slice(name.length + 3) ?? usual;
const root = path.join(import.meta.dirname, ".."), target = option("target"), toolchain = option("toolchain"), out = path.resolve(root, option("out", "dist"));
const stop = text => { console.error(text); process.exit(1); };
const arch = !target ? { x64: "x64", arm64: "arm64", ia32: "x86" }[process.arch] : target.startsWith("aarch64") ? "arm64" : target.startsWith("i686") ? "x86" : "x64";
const numbers = ["browser", "setup"].map(name => /^version = "(.+)"/m.exec(fs.readFileSync(path.join(root, "crates", name, "Cargo.toml"), "utf8"))[1]), [version] = numbers;
if (numbers[0] !== numbers[1]) stop(`The two programs have different versions: ${numbers.join(" and ")}.`);

const secret = process.env.DUST_UPDATE_KEY ?? path.join(os.homedir(), ".dust", "update-key.pem"), known = fs.readFileSync(path.join(root, "crates", "browser", "update-key.txt"), "utf8").trim();
if (!known || !fs.existsSync(secret)) stop("There is no update key yet. Run once: node shipping/new-key.mjs");
const key = fs.readFileSync(secret, "utf8"), { x, y } = createPublicKey(key).export({ format: "jwk" });
if (Buffer.concat([Buffer.from(x, "base64url"), Buffer.from(y, "base64url")]).toString("base64") !== known) stop("The secret key does not belong to crates/browser/update-key.txt. Installed copies would refuse this release.");

if (!process.argv.includes("--built")) execFileSync("cargo", [...(toolchain ? [`+${toolchain}`] : []), "build", "--release", "--locked", ...(target ? ["--target", target] : []), "-p", "browser", "-p", "setup"], { cwd: root, stdio: "inherit" });
const built = path.join(process.env.CARGO_TARGET_DIR ?? path.join(root, "target"), target, "release"), work = fs.mkdtempSync(path.join(os.tmpdir(), "dust-release-"));
try {
  const signing = process.env.DUST_SIGN;
  const seal = file => { if (signing) execSync(signing.replaceAll("{file}", `"${file}"`), { stdio: "inherit" }); return file; };
  const take = (name, as = name) => { const to = path.join(work, as); fs.copyFileSync(path.join(built, name), to); return to; };
  // Dust and its uninstaller are signed before they go into the installer, and the installer last: its signature covers all of it.
  const dust = seal(take("dust.exe")), uninstaller = seal(take("dust-setup.exe", "uninstall.exe")), name = `DustSetup-${arch}.exe`, setup = path.join(work, name);
  execFileSync(path.join(built, "dust-setup.exe"), ["--pack", dust, setup, uninstaller], { stdio: "inherit" });
  seal(setup);
  fs.mkdirSync(out, { recursive: true });
  fs.copyFileSync(setup, path.join(out, name));
  // Another architecture made before for the same version stays in the list.
  const listed = path.join(out, "dust-update.json"), earlier = fs.existsSync(listed) ? JSON.parse(fs.readFileSync(listed, "utf8")) : null, program = fs.readFileSync(setup);
  const files = (earlier?.version === version ? earlier.files.filter(f => f.arch !== arch) : []).concat({ arch, name, size: program.length, sha256: createHash("sha256").update(program).digest("hex") });
  const notes = option("notes") ? fs.readFileSync(option("notes"), "utf8").replaceAll("\r", "").trim() : earlier?.version === version ? earlier.notes : "", about = Buffer.from(JSON.stringify({ version, notes, files }, null, 1));
  const signature = sign("sha256", about, { key, dsaEncoding: "ieee-p1363" });
  if (!verify("sha256", about, { key: createPublicKey(key), dsaEncoding: "ieee-p1363" }, signature)) stop("The signature could not be checked.");
  fs.writeFileSync(listed, about);
  fs.writeFileSync(path.join(out, "dust-update.sig"), signature.toString("base64"));
  console.log(`\n${signing ? "Signed with Authenticode." : "Not signed with Authenticode (DUST_SIGN is not set): Windows will warn people who download it."}`);
  console.log(`For a release with the tag v${version}, add these files from ${out}:\n  ${[...files.map(f => f.name), "dust-update.json", "dust-update.sig"].join("\n  ")}`);
} finally { fs.rmSync(work, { recursive: true, force: true }); }
