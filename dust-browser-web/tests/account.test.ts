import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import {createHash} from "node:crypto";
import {NextRequest} from "next/server";
import {proxy} from "../src/proxy";
import {nextPath} from "../src/lib/next-path";
import {ownPicture} from "../src/lib/pictures";
import {postSchema} from "../src/lib/cms";
import {cloudOf,handlePicture,pictureKind,removePicture,sign,storePicture} from "../src/server/pictures";
import {handleAccount} from "../src/server/account";
import {handleAuth} from "../src/server/cms-api";
import {offered} from "../src/server/auth";
const env={DATABASE_URL:"postgresql://user:pass@invalid.example/db",BETTER_AUTH_SECRET:"a".repeat(40),BETTER_AUTH_URL:"https://dust.example"},cloud={CLOUDINARY_URL:"cloudinary://123456789012345:abcdefghijklmnop@my-cloud"};
const png=new Uint8Array(32);png.set([0x89,0x50,0x4e,0x47,0x0d,0x0a,0x1a,0x0a]);
test("signing in leads only to a page of this website",()=>{
 for(const good of ["/admin","/account","/ar/connect"])assert.equal(nextPath(good),good);
 for(const bad of [null,"","https://evil.example","//evil.example","/\\evil.example","/api/auth/sign-out","/sign-in","/ar/sign-in","/ar/reset-password","/x?y=//z","javascript:alert(1)","/a\nb"])assert.equal(nextPath(bad),"/account",String(bad));
});
test("a sign-up can't bring a role, a confirmed address or a short password",async()=>{
 const post=(path:string,body:unknown)=>handleAuth(new Request("https://dust.example/api/auth/"+path,{method:"POST",headers:{origin:"https://dust.example","content-type":"application/json"},body:JSON.stringify(body)}),env);
 const good={name:"A",email:"a@example.com",password:"long enough here"};
 for(const more of [{role:"admin"},{emailVerified:true},{password:"short"},{callbackURL:"https://evil.example"}])assert.equal((await post("sign-up/email",{...good,...more})).status,400,JSON.stringify(more));
 assert.equal((await post("sign-in/social",{provider:"google",callbackURL:"https://evil.example"})).status,400);
 assert.equal((await post("sign-in/social",{provider:"other"})).status,400);
 for(const path of ["change-email","delete-user","link-social","update-user","constructor","toString"])assert.equal((await post(path,{})).status,404,path);
});
test("only the ways that work are offered, and an account wants the right origin",async()=>{
 assert.deepEqual(offered({GOOGLE_CLIENT_ID:"x"}),{google:false,github:false});
 assert.deepEqual(offered({GITHUB_CLIENT_ID:"x",GITHUB_CLIENT_SECRET:"y"}),{google:false,github:true});
 const ways=await (await handleAccount(new Request("https://dust.example/api/v1/account/ways"),{...env,GOOGLE_CLIENT_ID:"id",GOOGLE_CLIENT_SECRET:"very secret"})).json();assert.deepEqual(ways,{ready:true,google:true,github:false,reset:false});
 for(const method of ["POST","DELETE"])assert.equal((await handleAccount(new Request("https://dust.example/api/v1/account/keys",{method,headers:{origin:"https://evil.example"}}),env)).status,403);
 assert.equal((await handleAccount(new Request("https://dust.example/api/v1/account",{headers:{authorization:"Bearer dust_"+"a".repeat(43)}}),env)).status,403,"a key of Dust doesn't open the account");
});
test("only Dust itself gets a session for its key, never a page",async()=>{
 const ask=(headers:Record<string,string>,method="POST")=>handleAccount(new Request("https://dust.example/api/v1/account/session",{method,headers}),env).then(r=>r.status),key="Bearer dust_"+"a".repeat(43);
 assert.deepEqual([await ask({authorization:key,origin:"https://dust.example"}),await ask({authorization:key,"sec-fetch-site":"same-origin"}),await ask({authorization:key},"GET"),await ask({}),await ask({authorization:"Bearer other"})],[403,403,405,401,401]);
});
test("the guard turns away other websites and sends strangers to the sign-in page",()=>{
 const go=(path:string,init:ConstructorParameters<typeof NextRequest>[1]={})=>proxy(new NextRequest("https://dust.example"+path,init));
 assert.equal(go("/api/v1/ai/chat",{method:"POST",headers:{"sec-fetch-site":"cross-site"}}).status,403);
 assert.equal(go("/api/v1/ai/chat",{method:"POST",headers:{"sec-fetch-site":"same-site"}}).status,403);
 for(const headers of [{"sec-fetch-site":"same-origin"},{}] as Record<string,string>[])assert.equal(go("/api/v1/problems",{method:"POST",headers}).status,200);
 assert.equal(go("/api/v1/account/picture",{method:"POST",headers:{"content-length":"9000000"}}).status,413);
 assert.equal(go("/api/v1/health",{headers:{"sec-fetch-site":"cross-site"}}).status,200);
 for(const [from,to] of [["/admin","/sign-in?next=/admin"],["/ar/account","/ar/sign-in?next=/ar/account"]])assert.equal(go(from).headers.get("location"),"https://dust.example"+to);
 assert.equal(go("/admin",{headers:{cookie:"__Secure-better-auth.session_token=x"}}).status,200);
});
test("a picture is known by its bytes, never by its name",()=>{
 assert.equal(pictureKind(png),"image/png");assert.equal(pictureKind(new TextEncoder().encode('<svg xmlns="x" onload="alert(1)"/>')),null);assert.equal(pictureKind(new TextEncoder().encode("GIF89a<script>alert(1)</script>")),null);assert.equal(pictureKind(new Uint8Array(2)),null);
});
test("Cloudinary gets a signed request, and the secret stays here",async()=>{
 assert.equal(cloudOf({}),null);assert.equal(cloudOf({CLOUDINARY_URL:"https://x"}),null);assert.equal(cloudOf(cloud)!.cloud,"my-cloud");
 assert.equal(await sign({b:"2",a:"1"},"s"),createHash("sha1").update("a=1&b=2s").digest("hex"));
 let url="",form:FormData|undefined;const fetcher:typeof fetch=async(u,o)=>{url=String(u);form=o!.body as FormData;return new Response("{}")};
 const kept=await storePicture(cloud,png,"covers",fetcher);assert.ok(ownPicture(kept));
 assert.equal(url,"https://api.cloudinary.com/v1_1/my-cloud/image/upload");
 const fields=Object.fromEntries([...form!].filter(([k])=>!["file","api_key","signature"].includes(k))) as Record<string,string>;
 assert.equal(form!.get("signature"),await sign(fields,"abcdefghijklmnop"));assert.ok(![...form!.values()].includes("abcdefghijklmnop"));
 await removePicture(cloud,kept!,fetcher);assert.equal(form!.get("public_id"),"dust"+kept!.slice(6,-5));
 assert.equal(await storePicture(cloud,new Uint8Array(40),"covers",fetcher),null);
 await assert.rejects(storePicture(cloud,png,"covers",async()=>new Response("{}",{status:401})));
});
test("only pictures of this website are handed out",async()=>{
 const own="/media/covers/11111111-1111-4111-8111-111111111111.webp",get=(path:string,type="image/webp")=>handlePicture(new Request("https://dust.example"+path),cloud,async()=>new Response("x",{headers:{"content-type":type}}));
 assert.equal((await get(own)).status,200);assert.equal((await get(own,"text/html")).status,404);
 for(const bad of ["/media/covers/../../x","/media/other/11111111-1111-4111-8111-111111111111.webp","/media/covers/a.svg","/media/https://evil.example"])assert.equal((await get(bad)).status,404,bad);
 const title=["A","ب","C"],post={slug:"new-article",category:"guides",title,description:title,paragraphs:[{title,body:title}],status:"draft"};
 assert.ok(postSchema.safeParse({...post,image:own}).success);for(const image of ["https://evil.example/a.webp","/media/people/11111111-1111-4111-8111-111111111111.webp","javascript:alert(1)"])assert.equal(postSchema.safeParse({...post,image}).success,false,image);
});
test("the administration has no sign-in form of its own, and nothing secret can reach the browser",()=>{
 assert.doesNotMatch(fs.readFileSync("src/components/admin.tsx","utf8"),/type="password"|sign-in\/email/);
 for(const f of fs.readdirSync("src/components",{recursive:true,encoding:"utf8"}).filter(f=>f.endsWith(".tsx"))){const s=fs.readFileSync("src/components/"+f,"utf8");if(/^"use client"/.test(s))assert.doesNotMatch(s,/@\/server\/|process\.env\.(?!NODE_ENV)/,f)}
 for(const f of [".gitignore",".vercelignore"])assert.match(fs.readFileSync(f,"utf8"),/^\.env\*$/m,f);
});
