import {gte,lt,sql} from "drizzle-orm";
import {z} from "zod";
import {database,type Environment} from "./db/client";
import {dailyMetrics,supportLimits} from "./db/schema";
import {metricKinds,metricPlatforms,metricChannels,metricDay,metricChannel,metricPlatform,emptyCounts,type MetricKind,type MetricReport} from "../lib/metrics";
const RETENTION_DAYS=90;
/** Nobody can fill the numbers or the database without end. It counts for all together, so no address is needed. */
const HOURLY=3000;
let lastPrune="";
export function privacySignal(req:Request){
 return req.headers.get("sec-gpc")==="1"||req.headers.get("dnt")==="1"||new URL(req.url).searchParams.get("measure")==="0";
}
export function speculative(req:Request){return /prefetch|prerender/i.test((req.headers.get("purpose")||"")+" "+(req.headers.get("sec-purpose")||""))}
export function optedIn(req:Request){return !privacySignal(req)&&req.headers.get("x-dust-metrics")==="1"&&!speculative(req)}
export async function recordMetric(env:Environment,kind:MetricKind,platform:unknown,channel:unknown){
 if(!env.DATABASE_URL||!metricKinds.includes(kind))return false;
 try {
  const db=database(env),day=metricDay(),window=Math.floor(Date.now()/3_600_000);
  const [used]=await db.insert(supportLimits).values({key:"metrics-global",window,count:1}).onConflictDoUpdate({target:supportLimits.key,set:{window,count:sql`case when ${supportLimits.window} = ${window} then ${supportLimits.count} + 1 else 1 end`}}).returning({count:supportLimits.count});
  if(used.count>HOURLY)return false;
  // One bounded UTC-day/category counter. No raw event records, client IDs, IPs,
  // URLs, user agents, versions or precise timestamps are persisted.
  await db.insert(dailyMetrics).values({day,kind,platform:metricPlatform(platform),channel:metricChannel(channel),count:1}).onConflictDoUpdate({target:[dailyMetrics.day,dailyMetrics.kind,dailyMetrics.platform,dailyMetrics.channel],set:{count:sql`${dailyMetrics.count}+1`}});
  if(lastPrune!==day){try{await db.delete(dailyMetrics).where(lt(dailyMetrics.day,metricDay(-(RETENTION_DAYS-1))));lastPrune=day}catch{/* metrics remain available */}}
  return true;
 }catch{return false;}
}
const completion=z.object({event:z.enum(["download_completed","install_completed","update_completed"]),platform:z.enum(metricPlatforms),channel:z.enum(metricChannels)}).strict();
async function boundedJson(req:Request){
 if(!req.headers.get("content-type")?.toLowerCase().startsWith("application/json")||!req.body)throw Error();
 const reader=req.body.getReader();let total=0,raw="";const decoder=new TextDecoder();
 while(true){const {value,done}=await reader.read();if(done)break;total+=value.byteLength;if(total>1024){await reader.cancel();throw Error();}raw+=decoder.decode(value,{stream:true});}
 return JSON.parse(raw+decoder.decode());
}
const response=(data:unknown,status=200)=>Response.json(data,{status,headers:{"Cache-Control":"no-store","X-Content-Type-Options":"nosniff"}});
export async function handleMetricReport(req:Request,env:Environment){
 if(req.method!=="POST")return response({error:{code:"METHOD_NOT_ALLOWED",message:"Use POST."}},405);
 if(!optedIn(req))return response({recorded:false,reason:"privacy_preference"});
 // Reject browser cross-origin use. Native apps do not need to send an Origin.
 const origin=req.headers.get("origin");if(origin&&origin!==new URL(req.url).origin)return response({error:{code:"ORIGIN_DENIED",message:"Cross-origin requests are not supported."}},403);
 let data;try{data=completion.parse(await boundedJson(req))}catch{return response({error:{code:"INVALID_REPORT",message:"Only a supported event, platform and channel are accepted."}},400);}
 const recorded=await recordMetric(env,data.event,data.platform,data.channel);
 return recorded?response({recorded:true}):response({recorded:false,error:{code:"METRICS_UNAVAILABLE",message:"Metrics are temporarily unavailable."}},503);
}
export async function readMetricReport(env:Environment,days:number):Promise<MetricReport>{
 if(![7,30,90].includes(days))throw Error("Range");
 const db=database(env),firstDay=metricDay(1-days),lastDay=metricDay(),previousStart=metricDay(1-days*2);
 const series=Array.from({length:days},(_,i)=>({day:metricDay(i-days+1),counts:emptyCounts()}));
 const map=new Map(series.map(d=>[d.day,d.counts]));
 const totals=emptyCounts(),previous=emptyCounts();
 const platforms=metricPlatforms.map(platform=>({platform,counts:emptyCounts()}));
 const channels=metricChannels.map(channel=>({channel,counts:emptyCounts()}));
 const rows=await db.select().from(dailyMetrics).where(gte(dailyMetrics.day,metricDay(-Math.min(days*2-1,RETENTION_DAYS-1))));
 for(const r of rows){
  if(!metricKinds.includes(r.kind)||!Number.isFinite(r.count)||r.count<0||r.day>lastDay)continue;
  if(r.day<firstDay){if(r.day>=previousStart)previous[r.kind]+=r.count;continue;}
  totals[r.kind]+=r.count;const bucket=map.get(r.day);if(bucket)bucket[r.kind]+=r.count;
  platforms.find(p=>p.platform===metricPlatform(r.platform))!.counts[r.kind]+=r.count;
  channels.find(c=>c.channel===metricChannel(r.channel))!.counts[r.kind]+=r.count;
 }
 if(lastPrune!==lastDay){try{await db.delete(dailyMetrics).where(lt(dailyMetrics.day,metricDay(-(RETENTION_DAYS-1))));lastPrune=lastDay}catch{}}
 return {days,firstDay,lastDay,totals,previous,series,platforms,channels,updatesConfigured:!!(env.DUST_UPDATE_MANIFEST_URL&&env.DUST_UPDATE_PUBLIC_KEY),retentionDays:RETENTION_DAYS};
}
