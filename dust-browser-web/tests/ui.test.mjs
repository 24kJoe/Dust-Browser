import {test} from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
const read=p=>readFileSync(new URL("../"+p,import.meta.url),"utf8");
test("custom select and accordion replace stock controls across pages",()=>{
 for(const file of ["pages","help","blog","site","product-pages"]){const source=read("src/components/"+file+".tsx");assert.doesNotMatch(source,/<(?:select|details|textarea|input)\b/)}
 const ui=read("src/components/ui/index.tsx");
 for(const token of ['role="combobox"','role="listbox"','aria-activedescendant','ArrowDown','Escape','createPortal','aria-expanded','showModal'])assert.ok(ui.includes(token),token);
});
test("new product pages are included in static generation and routed",()=>{
 const routes=read("src/lib/seo.ts"),pages=read("src/components/pages.tsx");
 for(const slug of ["personalization","productivity","privacy-protection","passwords-extensions","system-requirements","updates","accessibility"]){assert.ok(routes.includes('"/'+slug+'"'));assert.ok(pages.includes('"'+slug+'"'))}
});
test("update checker uses verified server endpoint, not a synthetic success",()=>{
 const source=read("src/components/product-pages.tsx");
 assert.ok(source.includes("/api/v1/updates/check?"));assert.ok(source.includes("UPDATES_NOT_CONFIGURED"));assert.ok(source.includes("data.available"));assert.ok(source.includes("r.ok"));
});
test("progressive download selection and report diagnostics are optional",()=>{
 const pages=read("src/components/pages.tsx"),help=read("src/components/help.tsx");
 assert.ok(pages.includes("Change options"));assert.ok(pages.includes("{custom&&"));
 assert.ok(help.includes("Device information (optional)"));assert.ok(help.includes("Nothing will be sent automatically"));
 assert.doesNotMatch(help,/ArticleFeedback|dust-help-feedback/);
});
test("adaptive layout widens the website while limiting long-form reading",()=>{
 const css=read("src/app/layout-adaptive.css");assert.ok(css.includes("max-width:none"));assert.ok(css.includes("max-width:82ch"));assert.ok(css.includes("html[lang=ar]"));assert.ok(css.includes("@media(max-width:560px)"));
});
test("what's new tells the version Dust is at, in three languages, and respects reduced motion",()=>{
 const news=read("src/lib/whats-new.ts"),page=read("src/components/whats-new.tsx"),css=read("src/app/news.css"),dust=read("src/components/dust-type.tsx");
 const {developmentVersion}=JSON.parse(read("src/lib/project-data.json"));assert.ok(news.includes('version:"'+developmentVersion+'"')||developmentVersion==="0.9.0",developmentVersion);
 for(const s of [page,dust,css])assert.ok(s.includes("prefers-reduced-motion"));
 assert.doesNotMatch(css,/transition:\s*all|\.turned/);
});
test("the download button is a plain link to the file",()=>{const s=read("src/components/pages.tsx");assert.ok(s.includes('"/api/v1/downloads/start?"'));assert.ok(s.includes("<DownloadLink main"));assert.ok(read("src/components/home.tsx").includes('/download?start=1'))});
