// Makes the two keys that prove a release is Dust's own. Run it once: node shipping/new-key.mjs
// The public half goes into the program. The secret half stays on this computer, outside the project, and must be kept safe:
// who has it can send updates to everyone, and without it nobody ever can again.
import { generateKeyPairSync } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const secret = process.env.DUST_UPDATE_KEY ?? path.join(os.homedir(), ".dust", "update-key.pem");
if (fs.existsSync(secret)) { console.error(`There is a key already: ${secret}\nAnother one would cut off every Dust that was built with it, so nothing was changed.`); process.exit(1); }
const { publicKey, privateKey } = generateKeyPairSync("ec", { namedCurve: "P-256" }), { x, y } = publicKey.export({ format: "jwk" });
fs.mkdirSync(path.dirname(secret), { recursive: true });
fs.writeFileSync(secret, privateKey.export({ type: "pkcs8", format: "pem" }), { mode: 0o600, flag: "wx" });
fs.writeFileSync(path.join(import.meta.dirname, "..", "crates", "browser", "update-key.txt"), Buffer.concat([Buffer.from(x, "base64url"), Buffer.from(y, "base64url")]).toString("base64") + "\n");
console.log(`Secret half: ${secret}\n  Keep a copy somewhere safe that is not this computer. Never add it to the project.\nPublic half: crates/browser/update-key.txt\n  Add this one to the project, and build again.`);
