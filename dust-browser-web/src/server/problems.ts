import {gte,lt,sql} from "drizzle-orm";
import {z} from "zod";
import {database,type Environment} from "./db/client";
import {problemReports,supportLimits} from "./db/schema";
import {clientAddress,limitKey} from "./client-address";
import {metricDay,metricChannels} from "../lib/metrics";
import {problemKinds,type ProblemGroup,type ProblemReport} from "../lib/problems";
const RETENTION_DAYS=90;
let lastPrune="";
const response=(data:unknown,status=200)=>Response.json(data,{status,headers:{"Cache-Control":"no-store","X-Content-Type-Options":"nosniff"}});
const fail=(status:number,code:string,message:string)=>response({error:{code,message}},status);
// Everything Dust may say. Whatever else is in a report, such as an address or a name, makes it invalid.
export const problemSchema=z.object({
 kind:z.enum(problemKinds),
 place:z.string().regex(/^[A-Za-z0-9_.:+/-]{1,80}$/).refine(p=>!p.includes("//")),
 ms:z.number().int().min(0).max(600_000),
 version:z.string().regex(/^\d{1,4}\.\d{1,4}\.\d{1,5}(-[a-z0-9.]{1,20})?$/),
 engine:z.string().regex(/^[\d.]{0,24}$/),
 windows:z.string().regex(/^\d{1,6}$/),
 memory:z.union([2,4,8,16,32,64].map(n=>z.literal(n))),
 channel:z.enum(metricChannels),
}).strict();
async function body(req:Request){
 if(!req.headers.get("content-type")?.toLowerCase().startsWith("application/json")||!req.body)throw Error();
 const reader=req.body.getReader(),decoder=new TextDecoder();let total=0,raw="";
 while(true){const {value,done}=await reader.read();if(done)break;total+=value.byteLength;if(total>1024){await reader.cancel();throw Error();}raw+=decoder.decode(value,{stream:true});}
 return JSON.parse(raw+decoder.decode());
}
export async function handleProblem(req:Request,env:Environment){
 if(req.method!=="POST")return fail(405,"METHOD_NOT_ALLOWED","Use POST.");
 // A web page cannot send this header to another site without being asked first, and that is never answered.
 if(req.headers.get("x-dust-problems")!=="1"||req.headers.get("origin"))return fail(403,"NOT_DUST","Only Dust itself reports problems.");
 let data;try{data=problemSchema.parse(await body(req))}catch{return fail(400,"INVALID_REPORT","Only the kind and place of a problem and the versions are accepted.");}
 if(!env.DATABASE_URL||!env.BETTER_AUTH_SECRET)return fail(503,"PROBLEMS_UNAVAILABLE","Reports are not kept here yet.");
 try{
  const db=database(env),window=Math.floor(Date.now()/3_600_000);
  for(const [key,max] of [[await limitKey(env,"problems",clientAddress(req,env),window),40],["problems-global",3000]] as const){
   const [counter]=await db.insert(supportLimits).values({key,window,count:1}).onConflictDoUpdate({target:supportLimits.key,set:{window,count:sql`case when ${supportLimits.window} = ${window} then ${supportLimits.count} + 1 else 1 end`}}).returning({count:supportLimits.count});
   if(counter.count>max)return fail(429,"RATE_LIMITED","Too many reports.");
  }
  const day=metricDay(),r=problemReports;
  await db.insert(r).values({day,kind:data.kind,place:data.place,version:data.version,engine:data.engine,windows:data.windows,memory:data.memory,channel:data.channel,count:1,worstMs:data.ms})
   .onConflictDoUpdate({target:[r.day,r.kind,r.place,r.version,r.engine,r.windows,r.memory,r.channel],set:{count:sql`${r.count}+1`,worstMs:sql`greatest(${r.worstMs},${data.ms})`}});
  if(lastPrune!==day){try{await db.delete(r).where(lt(r.day,metricDay(-(RETENTION_DAYS-1))));await db.delete(supportLimits).where(lt(supportLimits.window,window-24));lastPrune=day}catch{/* tried again tomorrow */}}
  return response({recorded:true});
 }catch{return fail(503,"PROBLEMS_UNAVAILABLE","Reports are temporarily unavailable.");}
}
type Row=typeof problemReports.$inferSelect;
/** One line for each place in the code, the most frequent first. */
export function groupProblems(rows:Row[]):ProblemGroup[]{
 const groups=new Map<string,ProblemGroup>(),add=<T,>(list:T[],value:T)=>{if(value!==""&&!list.includes(value))list.push(value)};
 for(const r of rows){
  const key=r.kind+" "+r.place;let g=groups.get(key);
  if(!g){g={kind:r.kind,place:r.place,count:0,worstMs:0,lastDay:r.day,versions:[],engines:[],windows:[],memory:[]};groups.set(key,g);}
  g.count+=r.count;g.worstMs=Math.max(g.worstMs,r.worstMs);if(r.day>g.lastDay)g.lastDay=r.day;
  add(g.versions,r.version);add(g.engines,r.engine);add(g.windows,r.windows);add(g.memory,r.memory);
 }
 return [...groups.values()].sort((a,b)=>b.count-a.count||b.lastDay.localeCompare(a.lastDay));
}
export async function readProblems(env:Environment,days:number):Promise<ProblemReport>{
 const firstDay=metricDay(1-days),rows=await database(env).select().from(problemReports).where(gte(problemReports.day,firstDay)).limit(20_000);
 return {days,firstDay,lastDay:metricDay(),total:rows.reduce((n,r)=>n+r.count,0),versions:[...new Set(rows.map(r=>r.version))].sort().reverse(),groups:groupProblems(rows).slice(0,300)};
}
