// Runs the parts of tests/drive.mjs at the same time, a few at once: with all of them the computer gets so slow that waiting runs out.
import { spawn } from "node:child_process";
import path from "node:path";

const waiting = [1, 9, 7, 5, 3, 2, 4, 6, 8, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 23, 24, 25], results = [];
const next = async () => {
  for (let part; (part = waiting.shift());) results.push(await new Promise(done => {
    let text = "";
    const child = spawn(process.execPath, [path.join(import.meta.dirname, "drive.mjs"), `--part=${part}`]);
    for (const stream of [child.stdout, child.stderr]) stream.on("data", d => { text += d; });
    child.on("exit", code => done({ part, text, code }));
  }));
};
await Promise.all([next(), next(), next(), next()]);
// Keep the latency checks clear of the other suites' engine startup work.
waiting.push(21); await next();
for (const { part, text } of results.sort((a, b) => a.part - b.part)) console.log(`-- part ${part}\n${text}`);
process.exit(results.some(r => r.code) ? 1 : 0);
