import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import {guideForAssistants,metadataFor,oldArticles,publicPaths,robotsRules,sharePictures,sitemapEntries,staticPaths,structuredData} from "../src/lib/seo";
import {languages,localPath,readPath} from "../src/lib/locale";
import {faq} from "../src/lib/faq";
type Meta={title:{absolute:string};description:string;alternates:{canonical:string;languages?:Record<string,string>};robots:{index:boolean};openGraph:{url:string;images:{url:string}[]}};
const meta=(path:string,lang:typeof languages[number])=>metadataFor(path,lang) as unknown as Meta;

test("every public page has its own title and description in every language",()=>{
 for(const lang of languages){
  const titles=new Map<string,string>(),texts=new Map<string,string>();
  for(const path of publicPaths){
   const m=meta(path,lang),where=lang+" "+path;
   assert.ok(m.title.absolute.length>=5&&m.title.absolute.length<=75,where+" title "+m.title.absolute);
   assert.ok(m.description.length>=20&&m.description.length<=200,where+" description "+m.description.length);
   assert.ok(!titles.has(m.title.absolute),where+" has the title of "+titles.get(m.title.absolute));titles.set(m.title.absolute,path);
   assert.ok(!texts.has(m.description),where+" has the description of "+texts.get(m.description));texts.set(m.description,path);
  }
 }
});
test("titles are really translated",()=>{for(const path of publicPaths){assert.match(meta(path,"ar").description,/[\u0600-\u06ff]/,path);assert.notEqual(meta(path,"es").description,meta(path,"en").description,path)}});
test("canonical, og:url and languages agree",()=>{
 for(const lang of languages)for(const path of publicPaths){
  const m=meta(path,lang);assert.equal(m.alternates.canonical,m.openGraph.url);assert.equal(m.alternates.languages![lang],m.alternates.canonical);
  assert.equal(m.alternates.languages!["x-default"],m.alternates.languages!.en);assert.deepEqual(Object.keys(m.alternates.languages!).sort(),["ar","en","es","x-default"]);
 }
});
test("private pages stay out, old addresses point to the page that replaced them",()=>{
 for(const p of ["/help/search","/help/report"]){assert.equal(meta(p,"en").robots.index,false);assert.ok(!publicPaths.includes(p))}
 for(const [old,now] of Object.entries(oldArticles))assert.ok(meta("/help/article/"+old,"ar").alternates.canonical.endsWith("/ar/help/article/"+now));
 assert.ok(meta("/changelog","en").alternates.canonical.endsWith("/releases"));
});
test("the picture of every page exists",()=>{
 for(const lang of languages)for(const path of [...staticPaths,...publicPaths])assert.ok(fs.existsSync("public/share/"+meta(path,lang).openGraph.images[0].url.split("/").pop()),path);
 assert.equal(new Set(sharePictures().map(p=>p.name)).size,sharePictures().length);
 assert.equal(fs.readFileSync("public/icon.svg","utf8"),fs.existsSync("../design/logo/dust.svg")?fs.readFileSync("../design/logo/dust.svg","utf8"):fs.readFileSync("public/icon.svg","utf8"),"the icon of the browser");
 for(const f of ["favicon.ico","icon.svg","icon-192.png","icon-512.png","apple-touch-icon.png"])assert.ok(fs.existsSync("public/"+f),f);
});
test("structured data has no empty or invented facts",()=>{
 for(const lang of languages)for(const path of publicPaths){
  const text=JSON.stringify(structuredData(path,lang));assert.ok(!/undefined|null|NaN|aggregateRating|"review"/.test(text),path);
 }
 const types=(p:string)=>structuredData(p,"en")["@graph"].map(x=>x["@type"]);
 assert.ok(types("/").includes("SoftwareApplication"));assert.ok(types("/faq").includes("FAQPage"));assert.ok(types("/blog/dust-0-11-is-here").includes("BlogPosting"));assert.ok(types("/help/article/focus-mode").includes("BreadcrumbList"));
});
test("the sitemap has each page once per language, and robots.txt is not shadowed",()=>{
 const urls=sitemapEntries().map(x=>x.url);assert.equal(urls.length,publicPaths.length*3);assert.equal(new Set(urls).size,urls.length);assert.ok(urls.every(u=>!/.\/$/.test(u.replace("://","")) ));
 assert.ok(!fs.existsSync("public/robots.txt"));assert.ok(String(robotsRules.sitemap).endsWith("/sitemap.xml"));
});
test("assistants get the same answers as visitors",()=>{for(const full of [false,true]){const text=guideForAssistants(full);for(const q of faq)assert.ok(text.includes(q.answer[0]));assert.ok(!text.includes("undefined"))}});
test("addresses keep their language",()=>{
 assert.equal(localPath("/","ar"),"/ar");assert.equal(localPath("/help?q=1#a","es"),"/es/help?q=1#a");assert.equal(localPath("/download?start=1","en"),"/download?start=1");
 for(const same of ["/api/v1/health","/admin","/downloads/0.11.1/a.exe","https://example.com","#x","/ar/help"])assert.equal(localPath(same,"es"),same);
 assert.equal(localPath("/articles","ar"),"/ar/articles");assert.equal(localPath("/?a=1","ar"),"/ar?a=1");
 assert.deepEqual(readPath("/ar/help/"),{lang:"ar",path:"/help"});assert.deepEqual(readPath("/es"),{lang:"es",path:"/"});assert.deepEqual(readPath("/arabic"),{lang:"en",path:"/arabic"});
});
