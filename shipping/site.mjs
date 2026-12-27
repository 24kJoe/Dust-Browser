// Puts the release that `make.mjs` made into the website, so that its download button and Dust's own updates find it there.
// Usage: node shipping/site.mjs [--from=dist] [--site=dust-browser-web]
// It publishes nothing: that happens when you deploy the website.
import { createHash, createPublicKey, verify } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const option = (name, usual) => process.argv.find(a => a.startsWith(`--${name}=`))?.slice(name.length + 3) ?? usual;
const root = path.join(import.meta.dirname, ".."), from = path.resolve(root, option("from", "dist")), site = path.resolve(root, option("site", "dust-browser-web"));
const stop = text => { console.error(text); process.exit(1); };
const isVersion = text => /^\d+\.\d+\.\d+(-[0-9A-Za-z]+(\.[0-9A-Za-z]+)*)?$/.test(text), isName = text => /^[A-Za-z0-9_-]+\.exe$/.test(text);
const about = fs.readFileSync(path.join(from, "dust-update.json")), signature = fs.readFileSync(path.join(from, "dust-update.sig"), "utf8").trim(), { version, notes, files } = JSON.parse(about);
if (!isVersion(version) || !files.every(f => isName(f.name))) stop(`This release has a strange name: ${version}`);

// The same checks as Dust makes, so that nothing goes onto the site that Dust would refuse.
const known = Buffer.from(fs.readFileSync(path.join(root, "crates", "browser", "update-key.txt"), "utf8").trim(), "base64");
const key = createPublicKey({ format: "jwk", key: { kty: "EC", crv: "P-256", x: known.subarray(0, 32).toString("base64url"), y: known.subarray(32).toString("base64url") } });
if (!verify("sha256", about, { key, dsaEncoding: "ieee-p1363" }, Buffer.from(signature, "base64"))) stop("The signature doesn't belong to these files. Run shipping/make.mjs again.");
for (const f of files) {
  const program = fs.readFileSync(path.join(from, f.name));
  if (program.length !== f.size || createHash("sha256").update(program).digest("hex") !== f.sha256) stop(`${f.name} is not the file that was signed. Run shipping/make.mjs again.`);
}

const listed = path.join(site, "src", "lib", "hosted-releases.json"), before = JSON.parse(fs.readFileSync(listed, "utf8")), channel = !version.includes("-") ? "stable" : /-beta/.test(version) ? "beta" : "nightly";
const folder = path.join(site, "public", "downloads", version);
fs.mkdirSync(folder, { recursive: true });
for (const name of [...files.map(f => f.name), "dust-update.json", "dust-update.sig"]) fs.copyFileSync(path.join(from, name), path.join(folder, name));
// The site carries its files inside itself, so only the newest installer of each channel stays. What older versions brought is still told.
const older = before.filter(r => r.version !== version).map(r => {
  if (r.channel !== channel || !isVersion(r.version)) return r;
  for (const f of r.files.map(f => f.name).filter(isName)) fs.rmSync(path.join(site, "public", "downloads", r.version, f), { force: true });
  return { ...r, files: [] };
});
const publishedAt = before.find(r => r.version === version)?.publishedAt ?? new Date().toISOString();
const list = [{ version, channel, publishedAt, notes, files: files.map(f => ({ name: f.name, platform: "windows", arch: f.arch, size: f.size, sha256: f.sha256 })) }, ...older];
fs.writeFileSync(listed, JSON.stringify(list, null, 1) + "\n");
const product = path.join(site, "src", "lib", "project-data.json"), data = JSON.parse(fs.readFileSync(product, "utf8"));
fs.writeFileSync(product, JSON.stringify({ ...data, developmentVersion: version, checkedAt: publishedAt.slice(0, 10) }, null, 2) + "\n");
console.log(`Dust ${version} is in the website now: ${path.relative(root, folder)}\nDeploy the website to publish it.`);
