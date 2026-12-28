import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import config from "../next.config";
import {posts} from "../src/lib/blog-content";
import {stories} from "../src/lib/whats-new";

test("every answer carries the protection headers",async()=>{
 const rules=await config.headers!(),of=(source:string)=>Object.fromEntries(rules.find(r=>r.source===source)!.headers.map(h=>[h.key,h.value]));
 const all=of("/:path*"),policy=all["Content-Security-Policy"];
 for(const part of ["default-src 'self'","object-src 'none'","base-uri 'self'","form-action 'self'","frame-ancestors 'none'","connect-src 'self'"])assert.ok(policy.includes(part),part);
 assert.ok(!/https?:|\*|unsafe-eval/.test(policy),"nothing from other addresses");
 assert.equal(all["X-Frame-Options"],"DENY");assert.equal(all["X-Content-Type-Options"],"nosniff");
 const admin=of("/admin/:path*");assert.match(admin["Cache-Control"],/no-store/);assert.match(admin["X-Robots-Tag"],/noindex/);
});
test("security.txt says where to report and has not run out",()=>{
 const text=fs.readFileSync("public/.well-known/security.txt","utf8");
 assert.match(text,/^Contact: https:/m);assert.ok(new Date(text.match(/^Expires: (.+)$/m)![1]).getTime()>Date.now(),"renew the date in security.txt");
});
test("every release has an article, complete in three languages",()=>{
 for(const {version} of stories){const name=version==="0.11.1"?"0.11":version.replace(/\.0$/,"");assert.ok(posts.some(p=>p.title[0].includes("Dust "+name)),version)}
 assert.equal(new Set(posts.map(p=>p.id)).size,posts.length);
 for(const p of posts){
  for(const words of [p.title,p.description,...p.paragraphs.flatMap(x=>[x.title,x.body])]){assert.equal(words.length,3,p.id);assert.ok(words.every(w=>w.trim()),p.id);assert.match(words[1],/[\u0600-\u06ff]/,p.id)}
  assert.ok(!/microsoft edge/i.test(JSON.stringify(p)),p.id);
 }
});
