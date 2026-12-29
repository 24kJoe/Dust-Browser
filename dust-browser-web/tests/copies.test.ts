import test from "node:test";
import assert from "node:assert/strict";
import {copySchema,seal,unseal} from "../src/server/copies";
import {feedbackSchema,handleFeedback} from "../src/server/feedback";
import {helpSchema,rulesFor,textsFor} from "../src/server/ai/help";
import type {Environment} from "../src/server/db/client";
const env={BETTER_AUTH_SECRET:"a".repeat(40)} as unknown as Environment;
test("a copy of settings can be read only for its own account and with the same secret",async()=>{
 const words=JSON.stringify({settings:{theme:"Dark"}}),sealed=await seal(env,"ada",words);
 assert.ok(!Buffer.from(sealed,"base64").toString("latin1").includes("Dark"));
 assert.equal(await unseal(env,"ada",sealed),words);
 assert.notEqual(await seal(env,"ada",words),sealed,"never the same twice");
 await assert.rejects(unseal(env,"bob",sealed));
 await assert.rejects(unseal({BETTER_AUTH_SECRET:"b".repeat(40)} as unknown as Environment,"ada",sealed));
});
test("a copy holds only the parts Dust may send",()=>{
 const good={seen:0,data:{settings:{},look:{},bookmarks:[{url:"https://a.example/",title:"A",at:5,folder:"Work"}],sites:[],shortcuts:{},skills:[]}};
 assert.ok(copySchema.safeParse(good).success);
 for(const extra of [{passwords:[]},{history:[]},{picture:"https://evil.example/x.png"}])assert.ok(!copySchema.safeParse({...good,data:{...good.data,...extra}}).success,Object.keys(extra)[0]);
 assert.ok(!copySchema.safeParse({...good,seen:-1}).success);
});
test("a rating is one to five stars, and other websites can't send any",async()=>{
 assert.ok(feedbackSchema.safeParse({stars:5,text:"Fast",version:"0.15.0",language:"ar"}).success);
 for(const bad of [{stars:0},{stars:6},{stars:2.5},{stars:3,text:"x".repeat(2001)},{stars:3,version:"<b>"},{stars:3,email:"a@b.c"}])assert.ok(!feedbackSchema.safeParse(bad).success,JSON.stringify(bad));
 assert.equal((await handleFeedback(new Request("https://dust.test/api/v1/feedback",{method:"POST",body:"{}"}),{} as Environment)).status,503);
});
test("the help box answers from the help articles, in three languages, and doesn't pass for a person",()=>{
 for(const lang of ["en","ar","es"] as const)assert.match(textsFor("bookmarks import",lang).texts,/^# /,lang);
 assert.ok(textsFor("bookmarks import","en").articles.length>0);
 assert.match(rulesFor("x"),/answers are automatic/);
 assert.ok(!helpSchema.safeParse({lang:"en",messages:[{role:"user",content:"x".repeat(601)}]}).success);
 assert.ok(!helpSchema.safeParse({lang:"en",messages:[{role:"system",content:"x"}]}).success);
});
