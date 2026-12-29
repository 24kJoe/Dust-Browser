import {desc,sql} from "drizzle-orm";
import {z} from "zod";
import {database,authConfigured,type Environment} from "./db/client";
import {feedback} from "./db/schema";
import {fail,originAllowed,readJson,respond} from "./http";
import {count,hourNow} from "./limits";
import {clientAddress,limitKey} from "./client-address";
export const feedbackSchema=z.object({stars:z.number().int().min(1).max(5),text:z.string().trim().max(2000).optional(),version:z.string().regex(/^\d{1,4}\.\d{1,4}\.\d{1,5}$/).optional(),language:z.enum(["en","ar","es"]).optional()}).strict();
/** Dust sends it from its own window. A page of another website is refused before this. */
export async function handleFeedback(req:Request,env:Environment){
 if(!authConfigured(env))return fail(503,"FEEDBACK_NOT_CONFIGURED","Feedback can't be kept here yet.");
 if(req.headers.get("origin")&&!originAllowed(req,env))return fail(403,"ORIGIN_DENIED","Request origin is not permitted.");
 let body;try{body=feedbackSchema.parse(await readJson(req,16_000))}catch{return fail(400,"INVALID_BODY","Choose one to five stars.")}
 try{
  const hour=hourNow();
  if(await count(env,await limitKey(env,"feedback",clientAddress(req,env),hour),hour)>5||await count(env,"feedback-all",hour)>300)return fail(429,"RATE_LIMITED","Too much at once. Try again later.");
  await database(env).insert(feedback).values({id:crypto.randomUUID(),stars:body.stars,text:body.text||null,version:body.version??null,language:body.language??null});
  return respond({ok:true});
 }catch{return fail(503,"FEEDBACK_UNAVAILABLE","Feedback can't be kept now.")}
}
export async function readFeedback(env:Environment){
 const db=database(env),n=sql<number>`count(*)::int`;
 const [stars,items]=await Promise.all([db.select({stars:feedback.stars,n}).from(feedback).groupBy(feedback.stars),db.select().from(feedback).orderBy(desc(feedback.createdAt)).limit(300)]);
 const by=[1,2,3,4,5].map(s=>stars.find(x=>x.stars===s)?.n??0),total=by.reduce((a,b)=>a+b,0);
 return {total,average:total?by.reduce((a,x,i)=>a+x*(i+1),0)/total:0,by,items};
}
