import {and,eq,sql} from "drizzle-orm";
import {z} from "zod";
import {database,type Environment} from "./db/client";
import {settingsCopies,user} from "./db/schema";
import {fail,readJson,respond} from "./http";
import {count} from "./limits";
import {whoAsks} from "./account";
/** The picture behind the homepage is the largest part. Vercel takes 4.5 MB at most. */
export const COPY_MOST=3_000_000;
const part=z.record(z.string().max(60),z.unknown());
export const copySchema=z.object({seen:z.number().int().min(0),data:z.object({
 settings:part,look:part,picture:z.string().max(2_800_000).regex(/^data:image\//).optional(),
 bookmarks:z.array(z.object({url:z.string().max(4000),title:z.string().max(1000),at:z.number().optional(),folder:z.string().max(1000).optional()})).max(20_000).optional(),
 sites:z.unknown().optional(),shortcuts:z.unknown().optional(),skills:z.unknown().optional(),
}).strict()}).strict();
const keyOf=async(env:Environment)=>crypto.subtle.importKey("raw",await crypto.subtle.digest("SHA-256",new TextEncoder().encode("dust settings|"+String(env.BETTER_AUTH_SECRET))),"AES-GCM",false,["encrypt","decrypt"]);
/** Bound to its account, so that one copy can't be put in the place of another. */
export async function seal(env:Environment,id:string,text:string){
 const iv=crypto.getRandomValues(new Uint8Array(12)),inside=await crypto.subtle.encrypt({name:"AES-GCM",iv,additionalData:new TextEncoder().encode(id)},await keyOf(env),new TextEncoder().encode(text));
 return Buffer.concat([iv,new Uint8Array(inside)]).toString("base64");
}
export async function unseal(env:Environment,id:string,sealed:string){
 const all=Buffer.from(sealed,"base64");
 return new TextDecoder().decode(await crypto.subtle.decrypt({name:"AES-GCM",iv:all.subarray(0,12),additionalData:new TextEncoder().encode(id)},await keyOf(env),all.subarray(12)));
}
/** Dust reads and writes the settings of its account. `seen` is the revision it knows, so that two computers don't write over each other. */
export async function handleCopy(req:Request,env:Environment){
 try{
  const who=await whoAsks(req,env);if(!who)return fail(401,"UNAUTHENTICATED","This key is not valid.");
  const db=database(env),t=settingsCopies;
  if(req.method==="GET"){
   const known=Number(new URL(req.url).searchParams.get("seen")??0);
   const [[me],[row]]=await Promise.all([db.select({name:user.name,email:user.email}).from(user).where(eq(user.id,who.id)).limit(1),db.select().from(t).where(eq(t.userId,who.id)).limit(1)]);
   const base={name:me.name,email:me.email,revision:row?.revision??0,savedAt:row?Math.floor(row.savedAt.getTime()/1000):0};
   if(!row||row.revision===known)return respond({...base,data:null});
   // Sealed with another secret than now: Dust writes a new one.
   const data=await unseal(env,who.id,row.sealed).then(JSON.parse,()=>null);
   return respond({...base,data});
  }
  if(req.method!=="PUT")return fail(405,"METHOD_NOT_ALLOWED","Use GET or PUT.");
  if(await count(env,"copy:"+who.id)>120)return fail(429,"RATE_LIMITED","Too many changes. Try again later.");
  let body;try{body=copySchema.parse(await readJson(req,COPY_MOST))}catch{return fail(400,"INVALID_BODY","These settings can't be kept.")}
  const sealed=await seal(env,who.id,JSON.stringify(body.data));
  const [row]=body.seen===0
   ?await db.insert(t).values({userId:who.id,revision:1,sealed}).onConflictDoNothing().returning({revision:t.revision})
   :await db.update(t).set({revision:sql`${t.revision} + 1`,sealed,savedAt:new Date()}).where(and(eq(t.userId,who.id),eq(t.revision,body.seen))).returning({revision:t.revision});
  return row?respond({revision:row.revision}):fail(409,"NEWER","Another computer has changed them.");
 }catch{return fail(503,"ACCOUNT_UNAVAILABLE","Accounts are temporarily unavailable.")}
}
