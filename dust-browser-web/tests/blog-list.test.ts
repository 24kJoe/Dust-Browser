import test from "node:test";
import assert from "node:assert/strict";
import {posts,withStored,type Post} from "../src/lib/blog-content";

const stored=(id:string,date:string):Post=>({...posts[0],id,date,title:["Stored","محفوظ","Guardado"]});
test("a few articles in the database do not hide the ones that came with the website",()=>{
 const id=posts.at(-1)!.id,all=withStored([stored(id,"2026-12-26T07:39:27.207Z")]);
 assert.deepEqual(new Set(all.map(p=>p.id)),new Set(posts.map(p=>p.id)));
 assert.equal(all.length,posts.length);
 assert.equal(all.find(p=>p.id===id)!.title[0],"Stored");
});
test("articles written in the administration join by date, newest first",()=>{
 const all=withStored([stored("written-later","2099-01-01T00:00:00.000Z"),stored("written-long-ago","2020-01-01T00:00:00.000Z")]);
 assert.equal(all[0].id,"written-later");assert.equal(all.at(-1)!.id,"written-long-ago");assert.equal(all.length,posts.length+2);
});
test("an empty database leaves the website's own articles",()=>assert.equal(withStored([]).length,posts.length));
