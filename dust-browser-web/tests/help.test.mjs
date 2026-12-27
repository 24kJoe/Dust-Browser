import test from "node:test";
import assert from "node:assert/strict";
import {articles,categories,categoryArticles,getArticle,getCategory,searchArticles,relatedArticles,popularIds} from "../src/lib/help-content.ts";
test("all 42 bilingual articles have unique IDs, valid categories and complete steps",()=>{
 assert.equal(articles.length,42);
 assert.equal(new Set(articles.map(a=>a.id)).size,articles.length);
 for(const a of articles){assert.ok(getCategory(a.category));for(const pair of [a.title,a.summary,...a.steps])assert.ok(pair[0].trim()&&pair[1].trim());assert.ok(a.steps.length>=2)}
 for(const c of categories)assert.ok(categoryArticles(c.id).length>=3);
 for(const id of popularIds)assert.ok(getArticle(id));
});
test("search handles English and normalized Arabic",()=>{
 assert.equal(searchArticles("slow video")[0].id,"slow-video-playback");
 assert.equal(searchArticles("حظر الإعلانات")[0].id,"ad-blocking");
 assert.ok(searchArticles("كلمات المرور").some(a=>a.id==="manage-passwords"));
 assert.equal(searchArticles("zzzzznotfound").length,0);
 assert.ok(searchArticles("","privacy").every(a=>a.category==="privacy"));
});
test("related articles exclude the current article and prioritize its topic",()=>{
 for(const a of articles){const related=relatedArticles(a);assert.ok(related.length>0);assert.ok(!related.some(r=>r.id===a.id));assert.equal(related[0].category,a.category)}
});
test("search indexes Spanish article titles and translated step content",()=>{assert.equal(searchArticles("Descargar e instalar Dust")[0].id,"install-dust");assert.ok(searchArticles("contraseñas").some(a=>a.id==="manage-passwords"));assert.ok(searchArticles("concentración").some(a=>a.id==="focus-mode"))});
test("every help article and category has an explicit Spanish translation",async()=>{
 const {default:site}=await import("../src/lib/site-es.json",{with:{type:"json"}});const {default:native}=await import("../src/lib/native-es.json",{with:{type:"json"}});const dict={...native,...site};
 for(const a of articles)for(const pair of [a.title,a.summary,...a.steps,...(a.note?[a.note]:[]),...(a.link?[a.link.label]:[])])assert.ok(dict[pair[0]],"Missing Spanish text: "+a.id+" — "+pair[0]);
 for(const c of categories)for(const pair of [c.title,c.description])assert.ok(dict[pair[0]],"Missing Spanish category: "+c.id);
});
