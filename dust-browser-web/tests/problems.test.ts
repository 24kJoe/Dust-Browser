import test from "node:test";
import assert from "node:assert/strict";
import {problemSchema,handleProblem,groupProblems} from "../src/server/problems";
import {clientAddress,limitKey} from "../src/server/client-address";
import {handleApi} from "../src/server/api.mjs";
const report={kind:"froze",place:"Ui:Reload",ms:2100,version:"0.11.1",engine:"143.0.3650.96",windows:"26200",memory:16,channel:"stable"};
const ask=(body:unknown=report,headers:Record<string,string>={"x-dust-problems":"1"},method="POST")=>new Request("https://dust.example/api/v1/problems",{method,headers:{"content-type":"application/json",...headers},body:method==="POST"?JSON.stringify(body):undefined});
test("a report about Dust says what, where and which versions, and nothing else",()=>{
 assert.ok(problemSchema.safeParse(report).success);
 for(const place of ["src/problems.rs:12","c0000005:dust.exe+1f0c","ui.js:12:4:TypeError"])assert.ok(problemSchema.safeParse({...report,place}).success,place);
 for(const bad of [{...report,url:"https://example.com"},{...report,place:"https://example.com/me"},{...report,place:"C:\\Users\\name"},{...report,place:"two words"},{...report,memory:13},{...report,version:"x"},{...report,kind:"other"}])assert.equal(problemSchema.safeParse(bad).success,false);
});
test("only Dust can report, not a page, and nothing is said to be kept without a database",async()=>{
 assert.equal((await handleApi(ask(),{})).status,503);
 assert.equal((await handleProblem(ask(undefined,{}),{})).status,403);
 assert.equal((await handleProblem(ask(undefined,{"x-dust-problems":"1",origin:"https://other.example"}),{})).status,403);
 assert.equal((await handleProblem(ask(undefined,undefined,"GET"),{})).status,405);
 assert.equal((await handleProblem(ask({...report,place:"x".repeat(3000)}),{})).status,400);
});
test("the same place in the code is one line, the most frequent first",()=>{
 const row={day:"2026-12-20",kind:"froze" as const,place:"Ui:Reload",version:"0.11.1",engine:"143.0",windows:"26200",memory:16,channel:"stable",count:2,worstMs:2100};
 const [first,second]=groupProblems([{...row,kind:"script",place:"ui.js:1:1:Error",worstMs:0},row,{...row,day:"2026-12-22",version:"0.12.0",memory:8,count:3,worstMs:900}]);
 assert.deepEqual(first,{kind:"froze",place:"Ui:Reload",count:5,worstMs:2100,lastDay:"2026-12-22",versions:["0.11.1","0.12.0"],engines:["143.0"],windows:["26200"],memory:[16,8]});
 assert.equal(second.kind,"script");
});
test("the address for the limits comes from the host's own header, and its key changes every hour",async()=>{
 const r=new Request("https://dust.example",{headers:{"cf-connecting-ip":"192.0.2.1","x-real-ip":"192.0.2.2"}});
 assert.equal(clientAddress(r,{VERCEL:"1"}),"192.0.2.2");assert.equal(clientAddress(r,{}),"192.0.2.1");
 const env={BETTER_AUTH_SECRET:"a-made-up-test-value"},key=await limitKey(env,"problems","192.0.2.1",1);
 assert.equal(key.includes("192"),false);assert.notEqual(key,await limitKey(env,"problems","192.0.2.1",2));
});
