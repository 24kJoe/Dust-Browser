// Runs the parts of tests/drive.mjs at the same time.
import { spawn } from "node:child_process";
import path from "node:path";

const results = await Promise.all([1, 2, 3, 4, 5, 6, 7].map(part => new Promise(done => {
  let text = "";
  const child = spawn(process.execPath, [path.join(import.meta.dirname, "drive.mjs"), `--part=${part}`]);
  for (const stream of [child.stdout, child.stderr]) stream.on("data", d => { text += d; });
  child.on("exit", code => done({ part, text, code }));
})));
for (const { part, text } of results) console.log(`-- part ${part}\n${text}`);
process.exit(results.some(r => r.code) ? 1 : 0);
