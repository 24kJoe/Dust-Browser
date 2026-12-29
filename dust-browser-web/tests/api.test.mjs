import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {allReleases,handleApi,normalizeRelease,selectUpdate,updateFeed} from "../src/server/api.mjs";
test("health works; no unsigned updater advertised",async()=>{const r=await handleApi(new Request("https://dust.test/api/v1/health"));assert.equal(r.status,200);assert.equal((await r.json()).updatesConfigured,false)});
test("invalid update query rejected",async()=>{const r=await handleApi(new Request("https://dust.test/api/v1/updates/check?version=wrong"));assert.equal(r.status,400)});
test("valid check fails closed without keys",async()=>{const r=await handleApi(new Request("https://dust.test/api/v1/updates/check?version=0.9.0&platform=windows&arch=x64&channel=stable"),{},[]);assert.equal(r.status,503);assert.equal((await r.json()).error.code,"UPDATES_NOT_CONFIGURED")});
test("update selection isolates versions, channels and platform",()=>{const base={platform:"windows",arch:"x64",channel:"stable"};assert.equal(selectUpdate([{...base,version:"0.9.0"},{...base,version:"1.1.0",channel:"beta"},{...base,version:"1.0.0"}],{...base,version:"0.9.0"}).version,"1.0.0")});
test("normalize release rejects draft, mismatched host and unsupported digest",()=>{const raw={tag_name:"v1.0.0",published_at:"2026-12-01T00:00:00Z",html_url:"https://github.com/24kJoe/Dust-Browser/releases/tag/v1.0.0",assets:[{name:"dust-windows-x64.exe",size:100,browser_download_url:"https://github.com/24kJoe/Dust-Browser/releases/download/v1.0.0/dust-windows-x64.exe",digest:"sha256:"+"0".repeat(64)},{name:"unsafe.exe",size:20,browser_download_url:"https://example.com/unsafe.exe"}]};const r=normalizeRelease(raw);assert.equal(r.assets.length,1);assert.equal(r.assets[0].arch,"x64");assert.equal(r.assets[0].sha256.length,64);assert.equal(normalizeRelease({...raw,draft:true}),null)});
test("product metadata distinguishes current development version from downloads",async()=>{const r=await handleApi(new Request("https://dust.test/api/v1/product"));const d=await r.json();assert.equal(d.developmentVersion,JSON.parse(readFileSync(new URL("../src/lib/project-data.json",import.meta.url),"utf8")).developmentVersion);assert.deepEqual(d.languages,["en","ar","es"]);assert.ok(!("installer" in d))});
test("private distribution requires a fully configured signed feed",async()=>{const r=await handleApi(new Request("https://dust.test/api/v1/releases"),{DUST_UPDATE_MANIFEST_URL:"https://releases.example/manifest.json"});assert.equal(r.status,503)});
const file={name:"DustSetup-x64.exe",platform:"windows",arch:"x64",size:100,sha256:"a".repeat(64)};
const here=[{version:"1.1.0",channel:"stable",publishedAt:"2026-12-26T00:00:00Z",notes:"New",files:[file]},{version:"1.0.0",channel:"stable",publishedAt:"2026-12-01T00:00:00Z",notes:"First",files:[]}];
const ask=(path,env={})=>handleApi(new Request("https://dust.test/api/v1/"+path),env,here);
test("Dust's feed has GitHub's shape and always names the signature",()=>{
 const feed=updateFeed("https://dust.test",here);assert.equal(feed.length,1);assert.equal(feed[0].tag_name,"v1.1.0");
 assert.deepEqual(feed[0].assets.map(a=>a.browser_download_url),["DustSetup-x64.exe","dust-update.json","dust-update.sig"].map(n=>"https://dust.test/downloads/1.1.0/"+n));
});
test("a hosted release is offered to older versions only, with its signature",async()=>{
 const older=await(await ask("updates/check?version=1.0.0&platform=windows&arch=x64&channel=stable")).json();assert.equal(older.available,true);assert.equal(older.update.signatureUrl,"https://dust.test/downloads/1.1.0/dust-update.sig");
 for(const q of ["version=1.1.0&platform=windows&arch=x64&channel=stable","version=1.0.0&platform=windows&arch=arm64&channel=stable","version=1.0.0&platform=windows&arch=x64&channel=beta"])assert.equal((await(await ask("updates/check?"+q)).json()).available,false,q);
});
test("the download starts from this site, and nothing else can be asked for",async t=>{
 t.mock.method(globalThis,"fetch",async()=>{throw Error("GitHub is away")});
 const r=await ask("downloads/start?version=1.1.0&channel=stable&asset=DustSetup-x64.exe");assert.equal(r.status,302);assert.equal(r.headers.get("location"),"/downloads/1.1.0/DustSetup-x64.exe");
 for(const q of ["version=1.0.0&channel=stable&asset=DustSetup-x64.exe","version=1.1.0&channel=stable&asset=..%2F..%2Fsecret","version=1.1.0&channel=beta&asset=DustSetup-x64.exe"])assert.equal((await ask("downloads/start?"+q)).status,404,q);
});
test("releases at GitHub join the ones here, and here wins for the same version",async()=>{
 await assert.rejects(allReleases({},async()=>{throw Error("away")},[]));
 const raw=v=>({tag_name:"v"+v,published_at:"2026-12-01T00:00:00Z",html_url:"https://github.com/24kJoe/Dust-Browser/releases/tag/v"+v,assets:[]});
 const all=await allReleases({},async()=>Response.json([raw("1.1.0"),raw("0.9.0")]),here);
 assert.deepEqual(all.map(r=>[r.version,r.assets.length]),[["1.1.0",1],["1.0.0",0],["0.9.0",0]]);
});
test("files named in the site's list are in the site and unchanged",async()=>{
 const {createHash}=await import("node:crypto");const list=JSON.parse(readFileSync(new URL("../src/lib/hosted-releases.json",import.meta.url),"utf8"));
 for(const r of list)for(const f of r.files){const b=readFileSync(new URL("../public/downloads/"+r.version+"/"+f.name,import.meta.url));assert.equal(b.length,f.size);assert.equal(createHash("sha256").update(b).digest("hex"),f.sha256)}
});
test("a slow GitHub never holds up what this site has itself",async()=>{
 const here=[{version:"1.0.0",channel:"stable",publishedAt:"2026-01-01T00:00:00Z",notes:"",files:[{name:"DustSetup-x64.exe",platform:"windows",arch:"x64",size:1,sha256:"0".repeat(64)}]}],at=Date.now();
 const all=await allReleases({DUST_RELEASE_REPOSITORY:"slow/one"},()=>new Promise(()=>{}),here);
 assert.deepEqual(all.map(r=>r.version),["1.0.0"]);assert.ok(Date.now()-at<3000);
});
const onMac={version:"1.2.0",test:true,publishedAt:"2026-12-29T00:00:00Z",name:"Dust-mac.dmg",url:"https://github.com/24kJoe/Dust-Browser/releases/download/mac-v1.2.0/Dust-mac.dmg",size:100,sha256:"c".repeat(64)};
const askMac=(path,mac=onMac,list=here)=>handleApi(new Request("https://dust.test/api/v1/"+path),{},list,mac);
test("one address leads straight to the Mac's installer, and nowhere else",async()=>{
 const r=await askMac("downloads/mac");assert.equal(r.status,302);assert.equal(r.headers.get("location"),onMac.url);
 assert.equal((await askMac("downloads/mac",null)).status,404);
 for(const url of ["https://example.com/Dust-mac.dmg","https://github.com/someone/else/releases/download/v1/Dust-mac.dmg","javascript:alert(1)"])assert.equal((await askMac("downloads/mac",{...onMac,url})).status,404,url);
});
test("nothing for the Mac ever reaches the updates of Windows",async t=>{
 // The newest release at GitHub is the Mac's. Neither its tag nor its file may count as a version of Dust for Windows.
 const raw={tag_name:"mac-v1.2.0",published_at:"2026-12-29T00:00:00Z",html_url:"https://github.com/24kJoe/Dust-Browser/releases/tag/mac-v1.2.0",assets:[{name:onMac.name,size:100,browser_download_url:onMac.url}]};
 assert.equal(normalizeRelease(raw),null);
 t.mock.method(globalThis,"fetch",async()=>Response.json([raw]));
 const feed=await(await askMac("updates/feed")).json();assert.deepEqual(feed.map(r=>r.tag_name),["v1.1.0"]);assert.doesNotMatch(JSON.stringify(feed),/mac|dmg/i);
 assert.equal((await(await askMac("releases/latest")).json()).release.version,"1.1.0");
 assert.equal((await(await askMac("updates/check?version=1.1.0&platform=windows&arch=x64&channel=beta")).json()).available,false);
 // Even one that was put into the wrong list by mistake.
 const wrong=[{...here[0],version:"1.2.0",files:[{...file,name:"Dust-mac.dmg",platform:"macos",arch:"arm64"}]},...here];
 assert.deepEqual(updateFeed("https://dust.test",wrong).map(r=>r.tag_name),["v1.1.0"]);
});
test("what the site says of the Mac's installer is whole, or nothing at all",()=>{
 const said=JSON.parse(readFileSync(new URL("../src/lib/mac-release.json",import.meta.url),"utf8"));if(said===null)return;
 assert.match(said.version,/^\d+\.\d+\.\d+$/);assert.equal(said.url,"https://github.com/24kJoe/Dust-Browser/releases/download/mac-v"+said.version+"/"+said.name);assert.match(said.sha256,/^[a-f0-9]{64}$/);assert.ok(said.size>50_000_000);assert.equal(typeof said.test,"boolean");
});
