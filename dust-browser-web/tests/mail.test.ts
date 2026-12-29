import test from "node:test";
import assert from "node:assert/strict";
import {canMail,resetLetter,resetLink,sendMail} from "../src/server/mail";
import {handleAuth} from "../src/server/cms-api";
const env={RESEND_API_KEY:"re_secret",EMAIL_FROM:"Dust <no-reply@dust.example>"};
test("without a key and a sender there is no way that leads nowhere",()=>{
 assert.ok(canMail(env));assert.ok(canMail({...env,EMAIL_FROM:"no-reply@dust.example"}));
 for(const more of [{RESEND_API_KEY:""},{EMAIL_FROM:""},{EMAIL_FROM:"Dust"},{EMAIL_FROM:"a@b.c\r\nBcc: x@y.z"}])assert.equal(canMail({...env,...more}),false,JSON.stringify(more));
});
test("the letter goes to one person, and its token to no server",async()=>{
 const link=resetLink("https://dust.example","ar","tok/en");assert.equal(link,"https://dust.example/ar/reset-password#tok%2Fen");assert.equal(new URL(link).pathname+new URL(link).search,"/ar/reset-password");
 for(const lang of ["en","ar","es"] as const){const l=resetLetter(link,lang);assert.ok(l.html.includes(`href="${link}"`)&&l.text.includes(link)&&l.subject.includes("Dust"),lang)}
 let sent:RequestInit|undefined,url="";await sendMail(env,"a@example.com",resetLetter(link,"en"),async(u,o)=>{url=String(u);sent=o;return new Response("{}")});
 assert.equal(url,"https://api.resend.com/emails");const body=JSON.parse(String(sent!.body));assert.deepEqual(body.to,["a@example.com"]);assert.equal(body.from,env.EMAIL_FROM);assert.ok(!String(sent!.body).includes("re_secret"));
 await assert.rejects(sendMail(env,"a@example.com",resetLetter(link,"en"),async()=>new Response("no",{status:403})),/^Error: Mail refused: 403$/);
});
test("the way back in a letter can't be chosen from outside",async()=>{
 const site={DATABASE_URL:"postgresql://user:pass@invalid.example/db",BETTER_AUTH_SECRET:"a".repeat(40),BETTER_AUTH_URL:"https://dust.example",...env};
 const post=(path:string,body:unknown,origin="https://dust.example")=>handleAuth(new Request("https://dust.example/api/auth/"+path,{method:"POST",headers:{origin,"content-type":"application/json"},body:JSON.stringify(body)}),site);
 for(const body of [{email:"a@example.com"},{email:"a@example.com",lang:"en",redirectTo:"https://evil.example"},{email:"a@example.com",lang:"xx"},{email:"nobody",lang:"en"}])assert.equal((await post("request-password-reset",body)).status,400,JSON.stringify(body));
 assert.equal((await post("reset-password",{token:"a".repeat(24),newPassword:"short"})).status,400);
 assert.equal((await post("request-password-reset",{email:"a@example.com",lang:"en"},"https://evil.example")).status,403);
 assert.equal((await handleAuth(new Request("https://dust.example/api/auth/reset-password/abc?callbackURL=/x"),site)).status,404);
});
