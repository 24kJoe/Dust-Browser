import test from "node:test";
import assert from "node:assert/strict";
import {privacySignal,optedIn,handleMetricReport,speculative} from "../src/server/metrics";
import {metricDay,metricChannel,metricPlatform,emptyCounts} from "../src/lib/metrics";
import {articlePath,articleSlugFromPath,validArticleSlug} from "../src/lib/article-url";
import {handleApi} from "../src/server/api.mjs";
const base="https://dust.example";
const req=(path="/api/v1/metrics/report",headers:Record<string,string>={},body:unknown={event:"update_completed",platform:"windows",channel:"stable"})=>new Request(base+path,{method:"POST",headers:{"content-type":"application/json",...headers},body:JSON.stringify(body)});
test("privacy signals take precedence over the app's opt-in header",async()=>{
 for(const headers of [{"sec-gpc":"1","x-dust-metrics":"1"},{"dnt":"1","x-dust-metrics":"1"}] as Record<string,string>[]){
  const r=req(undefined,headers);assert.equal(privacySignal(r),true);assert.equal(optedIn(r),false);assert.deepEqual(await (await handleMetricReport(r,{})).json(),{recorded:false,reason:"privacy_preference"});
 }
 assert.equal(privacySignal(req("/api/v1/metrics/report?measure=0")),true);
 assert.equal(optedIn(req()),false);
 assert.equal(speculative(req(undefined,{"sec-purpose":"prefetch"})),true);
});
test("completion endpoint rejects arbitrary identifiers and unenforced cross-origin reporting",async()=>{
 const a=await handleMetricReport(req(undefined,{"x-dust-metrics":"1"},{event:"update_completed",platform:"windows",channel:"stable",deviceId:"unique"}),{});
 assert.equal(a.status,400);
 const b=await handleMetricReport(req(undefined,{"x-dust-metrics":"1",origin:"https://other.example"}),{});assert.equal(b.status,403);
 const c=await handleMetricReport(req(undefined,{"x-dust-metrics":"1"}),{});assert.equal(c.status,503);
 const d=await handleApi(new Request(base+"/api/v1/downloads/start?url=https://other.example"),{});assert.equal(d.status,400);
});
test("aggregation dimensions and article paths are bounded",()=>{
 assert.equal(metricDay(-1,new Date("2026-01-01T00:00:00Z")),"2025-12-31");
 assert.equal(metricPlatform("fingerprint"),"unknown");assert.equal(metricChannel("private"),"unknown");
 assert.equal(Object.values(emptyCounts()).reduce((a,b)=>a+b,0),0);
 assert.equal(articlePath("how-dust-releases-work"),"/blog/how-dust-releases-work");
 assert.equal(articleSlugFromPath("/blog/how-dust-releases-work/"),"how-dust-releases-work");
 assert.equal(validArticleSlug("article"),false);assert.equal(articleSlugFromPath("/blog/../admin"),null);
});
