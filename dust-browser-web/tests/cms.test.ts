import test from "node:test";
import assert from "node:assert/strict";
import {handleAdmin,handleAuth,handleContent} from "../src/server/cms-api";
import {postSchema,releaseSchema} from "../src/lib/cms";
import {authConfigured} from "../src/server/db/client";
const request=(path:string,method="GET")=>new Request("https://dust.example"+path,{method});
const title:[string,string,string]=["English","العربية","Español"];
test("admin and auth fail closed without configured secrets",async()=>{
 const admin=await handleAdmin(request("/api/admin/posts"),{});
 assert.equal(admin.status,503);assert.equal(admin.headers.get("cache-control"),"no-store");
 assert.equal((await admin.json()).error.code,"ADMIN_NOT_CONFIGURED");
 assert.equal((await handleAuth(request("/api/auth/sign-in/email","POST"),{})).status,503);
 assert.equal((await handleAuth(request("/api/auth/sign-up/email","POST"),{})).status,503);assert.equal((await handleAuth(request("/api/auth/update-user","POST"),{})).status,404);
 assert.equal((await handleContent(request("/api/v1/content/posts"),{})).status,503);
 assert.equal((await handleContent(request("/api/v1/content/posts","POST"),{})).status,405);
});
test("admin requires valid configured origin for mutations",async()=>{
 const env={DATABASE_URL:"postgresql://user:pass@invalid.example/db",BETTER_AUTH_SECRET:"a".repeat(40),BETTER_AUTH_URL:"https://dust.example"};
 assert.equal(authConfigured(env),true);
 assert.equal((await handleAdmin(request("/api/admin/posts","POST"),env)).status,403);
 assert.equal((await handleAuth(request("/api/auth/sign-in/email","POST"),env)).status,403);
 assert.equal(authConfigured({...env,BETTER_AUTH_URL:"http://dust.example"}),false);
});
test("content and release validation",()=>{
 const post={slug:"new-article",category:"guides",image:"silk",title,description:title,paragraphs:[{title,body:title}],status:"draft"};
 assert.equal(postSchema.safeParse(post).success,true);
 assert.equal(postSchema.safeParse({...post,slug:"../bad"}).success,false);
 assert.equal(postSchema.safeParse({...post,title:["Missing","",""]}).success,false);
 assert.equal(postSchema.safeParse({...post,role:"admin"}).success,false);
 assert.equal(releaseSchema.safeParse({version:"1.0.0-beta.1",channel:"stable",title,notes:title,status:"published"}).success,false);
 assert.equal(releaseSchema.safeParse({version:"1.0.0-beta.1",channel:"beta",title,notes:title,status:"published"}).success,true);
});
test("support submission is disabled without setup and rejects cross-origin writes",async()=>{
 assert.equal((await handleContent(request("/api/v1/content/support","POST"),{})).status,503);
 assert.equal((await handleContent(request("/api/v1/content/support","POST"),{DATABASE_URL:"postgresql://user:pass@invalid.example/db",BETTER_AUTH_SECRET:"a".repeat(40),BETTER_AUTH_URL:"https://dust.example"})).status,403);
});
