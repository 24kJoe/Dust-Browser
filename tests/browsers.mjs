// Makes folders like those of other browsers, with made-up things in them.
import fs from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";

const ints = (...n) => { const b = Buffer.alloc(n.length * 4); n.forEach((v, i) => b.writeInt32LE(v, i * 4)); return b; };
const filled = b => Buffer.concat([b, Buffer.alloc((4 - b.length % 4) % 4)]);
const command = (id, ...body) => { const b = Buffer.concat(body), head = Buffer.alloc(3); head.writeUInt16LE(b.length + 1); head[2] = id; return Buffer.concat([head, b]); };
const went = (tab, url, title) => command(6, ints(0, tab, 0, Buffer.byteLength(url)), filled(Buffer.from(url)), ints(title.length), filled(Buffer.from(title, "utf16le")));
const now = Math.floor(Date.now() / 1000), micros = s => (BigInt(s) + 11644473600n) * 1000000n;

export function makeBrowsers(home) {
  const chrome = path.join(home, "Google/Chrome/User Data"), fox = path.join(home, "Mozilla/Firefox");
  const profile = (folder, name, busy) => {
    const at = path.join(chrome, folder); fs.mkdirSync(path.join(at, "Sessions"), { recursive: true });
    const page = n => ({ type: "url", name: `${name} ${n}`, url: `https://${folder.replace(" ", "")}${n}.test/`, date_added: String(micros(now)) });
    fs.writeFileSync(path.join(at, "Bookmarks"), JSON.stringify({ roots: { bookmark_bar: { children: [page(1), { type: "folder", name: "News", children: [page(2), { type: "folder", name: "Local", children: [page(3)] }] }] }, other: { children: [{ type: "url", name: "Shared", url: "https://shared.test/" }] } } }));
    const db = new DatabaseSync(path.join(at, "History"));
    db.exec("PRAGMA journal_mode = WAL; CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, hidden INTEGER DEFAULT 0); CREATE TABLE visits(id INTEGER PRIMARY KEY, url INTEGER, visit_time INTEGER, transition INTEGER)");
    [["https://read.test/a", "Read A", 0x30000000], ["https://bank.test/secret", "Bank", 0x30000000], ["https://frame.test/", "A frame", 0x30000003], ["https://hop.test/", "A step between", 0x10000000]].forEach(([url, title, kind], i) => {
      db.prepare("INSERT INTO urls(id, url, title) VALUES(?, ?, ?)").run(i + 1, url, title); db.prepare("INSERT INTO visits(url, visit_time, transition) VALUES(?, ?, ?)").run(i + 1, micros(now - 60 * i - 5), kind);
    });
    if (!busy) db.close();
    const group = [7, 0, 8, 0];
    fs.writeFileSync(path.join(at, "Sessions/Session_1"), Buffer.concat([Buffer.from("SNSS"), ints(3), command(0, ints(1, 10)), command(0, ints(1, 11)), command(2, ints(11, 1)), went(10, `https://${name.toLowerCase()}.test/trip`, "Trip page"), went(11, "https://alone.test/", "Alone"),
      command(25, ints(10, 0, ...group, 1, 0)), command(27, ints(0, ...group, 4), Buffer.from("Trip", "utf16le"), ints(4))]));
    return db;
  };
  fs.mkdirSync(chrome, { recursive: true });
  fs.writeFileSync(path.join(chrome, "Local State"), JSON.stringify({ profile: { info_cache: { Default: { name: "Home" }, "Profile 1": { name: "Work" }, "Profile 2": { name: "Gone" } } } }));
  profile("Default", "Home"); const open = profile("Profile 1", "Work", true);
  const place = path.join(fox, "Profiles/x.default"); fs.mkdirSync(place, { recursive: true });
  fs.writeFileSync(path.join(fox, "profiles.ini"), "[Profile0]\nName=fox\nIsRelative=1\nPath=Profiles/x.default\n");
  const db = new DatabaseSync(path.join(place, "places.sqlite"));
  db.exec(`CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT, hidden INTEGER DEFAULT 0); CREATE TABLE moz_historyvisits(id INTEGER PRIMARY KEY, place_id INTEGER, visit_date INTEGER, visit_type INTEGER);
    CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, position INTEGER, title TEXT, dateAdded INTEGER, guid TEXT);
    INSERT INTO moz_places(id, url, title) VALUES(1, 'https://fox.test/', 'Fox'), (2, 'https://tagged.test/', 'Tagged');
    INSERT INTO moz_historyvisits(place_id, visit_date, visit_type) VALUES(1, ${now}000000, 1), (2, ${now}000000, 4);
    INSERT INTO moz_bookmarks VALUES(1, 2, NULL, 0, 0, '', 0, 'root________'), (2, 2, NULL, 1, 0, 'menu', 0, 'menu________'), (3, 2, NULL, 2, 0, 'Outer', 0, 'a'), (4, 2, NULL, 3, 0, 'Inner', 0, 'b'), (5, 1, 1, 4, 0, 'Fox page', ${now}000000, 'c'), (6, 2, NULL, 1, 1, 'tags', 0, 'tags________'), (7, 2, NULL, 6, 0, 'atag', 0, 'd'), (8, 1, 2, 7, 0, NULL, 0, 'e')`);
  db.close();
  return { close: () => open.close(), files: () => { const all = {}; const walk = d => { for (const f of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, f.name); if (f.isDirectory()) walk(p); else all[p] = fs.readFileSync(p).toString("base64"); } }; walk(home); return all; } };
}
