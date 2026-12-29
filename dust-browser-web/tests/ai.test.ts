import test from "node:test";
import assert from "node:assert/strict";
import {able,chatSchema,handleAi} from "../src/server/ai";
import {ask,NoAnswer,withoutThoughts} from "../src/server/ai/ask";
import {configured,inEurope,providers} from "../src/server/ai/providers";
import {readAnswer} from "../src/lib/answer";
const env={DATABASE_URL:"postgresql://user:pass@invalid.example/db",BETTER_AUTH_SECRET:"a".repeat(40),BETTER_AUTH_URL:"https://dust.example"};
const all=Object.fromEntries(providers.map(p=>[p.key,"secret-"+p.id])),stream=(...parts:string[])=>new Response(new ReadableStream({start(c){for(const p of parts)c.enqueue(new TextEncoder().encode(p));c.close()}}),{headers:{"content-type":"text/event-stream"}});
const word=(content:string,finish:string|null=null)=>"data: "+JSON.stringify({choices:[{delta:{content},finish_reason:finish}]})+"\n\n";
const groq=()=>configured({GROQ_API_KEY:"secret-key"})[0];
const failed=async(answer:()=>Promise<Response>|Response)=>{try{await ask(groq(),"m",[],new AbortController().signal,async()=>answer());return null}catch(e){assert.ok(e instanceof NoAnswer);return e}};

test("only services with a key are asked, and those that cost money not by themselves",()=>{
 assert.deepEqual(configured({}),[]);
 const free=configured({...all,CLOUDFLARE_BASE_URL:"https://api.cloudflare.com/client/v4/accounts/x/ai/v1/"});
 assert.ok(free.length>=8);assert.ok(free.every(p=>p.plan!=="paid"));assert.equal(free.find(p=>p.id==="cloudflare")!.url,"https://api.cloudflare.com/client/v4/accounts/x/ai/v1");
 assert.ok(configured({...all,AI_ALLOW_PAID:"1"}).some(p=>p.id==="openai"));
 assert.ok(!configured({...all,CLOUDFLARE_BASE_URL:"http://inside.example"}).some(p=>p.id==="cloudflare"),"only https");
 assert.deepEqual(configured({GROQ_API_KEY:"two\r\nlines"}),[],"no second header line");
 assert.deepEqual(configured({GROQ_API_KEY:"x",AI_MODELS_GROQ:"a, b"})[0].models,["a","b"]);
 assert.ok(providers.every(p=>p.id==="cloudflare"||p.url.startsWith("https://")));
});
test("a page never goes to a service that learns from it, and Gemini's free plan not to Europe",()=>{
 const list=configured(all),marks=new Map(list.map(p=>[p.id,"m"])),names=(about:object)=>able(list,marks,[],0,{letters:100,page:false,europe:false,...about}).map(p=>p.id);
 assert.ok(names({}).includes("gemini"));assert.ok(!names({europe:true}).includes("gemini"));
 const page=names({page:true});assert.ok(page.includes("groq"));for(const id of ["gemini","mistral","openrouter","longcat","bytez"])assert.ok(!page.includes(id),id);
 assert.ok(!names({letters:60_000}).includes("groq"),"too long for it");
 const from=(c?:string)=>new Request("https://dust.example",{headers:c?{"x-vercel-ip-country":c}:{}});
 assert.equal(inEurope(from("DE"),{VERCEL:"1"}),true);assert.equal(inEurope(from("EG"),{VERCEL:"1"}),false);assert.equal(inEurope(from(),{VERCEL:"1"}),true,"unknown counts as the stricter one");
});
test("a service that refused rests, until its time is over or its key is a new one",()=>{
 const list=configured({GROQ_API_KEY:"x"}),about={letters:1,page:false,europe:false},rest=[{id:"groq",restUntil:new Date(1000),keyMark:"old"}];
 assert.equal(able(list,new Map([["groq","old"]]),rest,500,about).length,0);
 assert.equal(able(list,new Map([["groq","old"]]),rest,1000,about).length,1);
 assert.equal(able(list,new Map([["groq","new"]]),rest,500,about).length,1);
});
test("each refusal is understood, so that the next one is asked",async()=>{
 for(const [status,why] of [[401,"key"],[403,"key"],[402,"credit"],[429,"limit"],[404,"model"],[400,"model"],[500,"busy"],[503,"busy"]] as const)assert.equal((await failed(()=>new Response("{}",{status})))?.why,why,String(status));
 assert.equal((await failed(()=>new Response("",{status:429,headers:{"retry-after":"120"}})))?.seconds,120);
 assert.equal((await failed(()=>new Response("",{status:429,headers:{"retry-after":"9999999"}})))?.seconds,86_400);
 assert.equal((await failed(()=>stream("data: [DONE]\n\n")))?.why,"empty");
 assert.equal((await failed(()=>stream('data: {"error":{"message":"x"}}\n\n')))?.why,"busy");
 assert.equal((await failed(()=>{throw new TypeError("fetch failed")}))?.why,"busy");
 const e=await failed(()=>new Response("secret-key is wrong",{status:401}));assert.ok(!JSON.stringify([e?.message,e?.stack]).includes("secret-key"),"the key is told nowhere");
});
test("one that says nothing is given up after a while",async()=>{
 const silent:typeof fetch=(_,o)=>new Promise((_,no)=>o!.signal!.addEventListener("abort",()=>no(new Error("aborted"))));
 await assert.rejects(ask(groq(),"m",[],new AbortController().signal,silent,30),(e:NoAnswer)=>e.why==="busy");
});
test("an answer is put together however it is cut, without the thoughts",async()=>{
 const text=word("<thi")+word("nk>secret plan</think>\n\n")+word("مرحبا ")+word("بك","length")+"data: [DONE]\n\n",bytes=new TextEncoder().encode(text),cut=new Response(new ReadableStream({start(c){for(let i=0;i<bytes.length;i+=7)c.enqueue(bytes.slice(i,i+7));c.close()}}));
 let sent:RequestInit|undefined;const a=await ask(groq(),"model",[{role:"user",content:"hi"}],new AbortController().signal,async(_,o)=>{sent=o;return cut});
 let got=a.first;for await(const w of a.rest())got+=w;
 assert.equal(got,"مرحبا بك");assert.equal(a.long,true);
 assert.equal((sent!.headers as Record<string,string>).Authorization,"Bearer secret-key");assert.equal(sent!.redirect,"error","the key follows no redirect");
 const plain=withoutThoughts();assert.equal(plain("<b>")+plain("x"),"<b>x");
});
test("only questions and answers are taken: no rules, models or roles of one's own",()=>{
 const ok={messages:[{role:"user",content:"hi"}]};assert.ok(chatSchema.safeParse(ok).success);
 for(const bad of [{messages:[]},{messages:[{role:"system",content:"x"}]},{messages:[{role:"assistant",content:"x"}]},{...ok,model:"gpt"},{messages:[{role:"user",content:"x".repeat(70_001)}]}])assert.equal(chatSchema.safeParse(bad).success,false);
});
test("nobody asks without an account, or from another website",async()=>{
 const post=(headers:Record<string,string>)=>new Request("https://dust.example/api/v1/ai/chat",{method:"POST",headers:{"content-type":"application/json",...headers},body:"{}"});
 assert.equal((await handleAi(post({}),{})).status,503);
 assert.equal((await handleAi(post({}),env)).status,403);
 assert.equal((await handleAi(post({origin:"https://other.example"}),env)).status,403);
 for(const a of ["Bearer x","Basic abc","Bearer dust_short"])assert.equal((await handleAi(post({authorization:a}),env)).status,401,a);
});
test("the page reads what the server sends",async()=>{
 const parts=[];for await(const p of readAnswer(stream('data: {"from":"Groq"}\n\nda','ta: {"text":"a"}\n\n','data: {"end":"done"}\n\n').body!))parts.push(p);
 assert.deepEqual(parts,[{from:"Groq"},{text:"a"},{end:"done"}]);
});
