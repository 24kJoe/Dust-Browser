import {and,eq,sql} from "drizzle-orm";
import {z} from "zod";
import {database,authConfigured,type Environment} from "./db/client";
import {createAuth,offered} from "./auth";
import {canMail} from "./mail";
import {accessKeys,account,session as sessions,settingsCopies,user} from "./db/schema";
import {handleEnter,madeBy} from "./enter";
import {fail,originAllowed,readBytes,readJson,respond,sha256} from "./http";
import {count} from "./limits";
import {handleCopy} from "./copies";
import {cloudOf,removePicture,storePicture,PICTURE_MOST} from "./pictures";
import {ownPicture} from "../lib/pictures";
export type Asking={id:string;known:boolean};
const KEYS=10;
/** Dust shows a key of the account, the website its session. Nothing else counts. */
export async function whoAsks(req:Request,env:Environment):Promise<Asking|null>{
 const shown=req.headers.get("authorization");
 if(shown){
  const key=/^Bearer (dust_[A-Za-z0-9_-]{43})$/.exec(shown)?.[1];if(!key)return null;
  const db=database(env),[row]=await db.select({key:accessKeys.id,day:accessKeys.lastUsed,id:user.id,known:user.emailVerified}).from(accessKeys).innerJoin(user,eq(user.id,accessKeys.userId)).where(eq(accessKeys.hash,await sha256(key))).limit(1);
  if(!row)return null;
  const today=new Date().toISOString().slice(0,10);
  if(row.day!==today)await db.update(accessKeys).set({lastUsed:today}).where(eq(accessKeys.id,row.key));
  return {id:row.id,known:row.known};
 }
 const session=await createAuth(env).api.getSession({headers:req.headers});
 return session?{id:session.user.id,known:session.user.emailVerified}:null;
}
export async function handleAccount(req:Request,env:Environment){
 const path=new URL(req.url).pathname.replace(/\/$/,""),method=req.method;
 if(path==="/api/v1/account/ways"&&method==="GET")return respond({ready:authConfigured(env),...offered(env),reset:canMail(env)});
 if(!authConfigured(env))return fail(503,"AUTH_NOT_CONFIGURED","Accounts are not set up here.");
 // The two parts that Dust itself may use, with its key.
 if(path==="/api/v1/account/session")return handleEnter(req,env);
 if(path==="/api/v1/account/settings"&&req.headers.get("authorization"))return handleCopy(req,env);
 if(method!=="GET"&&!originAllowed(req,env))return fail(403,"ORIGIN_DENIED","Request origin is not permitted.");
 // An account is only managed from the website, never with a key that was handed to a program.
 if(req.headers.get("authorization"))return fail(403,"SESSION_ONLY","Manage your account on the website.");
 try{
  const session=await createAuth(env).api.getSession({headers:req.headers});if(!session)return fail(401,"UNAUTHENTICATED","Sign in first.");
  const db=database(env),me=session.user.id;
  if(path==="/api/v1/account"&&method==="GET"){
   const [[row],ways,keys,[copy]]=await Promise.all([
    db.select({name:user.name,email:user.email,known:user.emailVerified,image:user.image,role:user.role,createdAt:user.createdAt}).from(user).where(eq(user.id,me)).limit(1),
    db.select({id:account.providerId}).from(account).where(eq(account.userId,me)),
    db.select({id:accessKeys.id,name:accessKeys.name,createdAt:accessKeys.createdAt,lastUsed:accessKeys.lastUsed}).from(accessKeys).where(eq(accessKeys.userId,me)).orderBy(accessKeys.createdAt),
    db.select({savedAt:settingsCopies.savedAt}).from(settingsCopies).where(eq(settingsCopies.userId,me)).limit(1)]);
   return respond({user:{name:row.name,email:row.email,known:row.known,admin:row.role==="admin",createdAt:row.createdAt,image:ownPicture(row.image)?row.image:null},ways:ways.map(w=>w.id),keys,pictures:!!cloudOf(env),copy:copy?.savedAt??null});
  }
  if(path==="/api/v1/account"&&method==="DELETE"){
   let raw;try{raw=z.object({email:z.string().max(254)}).strict().parse(await readJson(req,1024))}catch{return fail(400,"INVALID_BODY","Type your email address to confirm.")}
   const [row]=await db.select({email:user.email,role:user.role,image:user.image}).from(user).where(eq(user.id,me)).limit(1);
   if(raw.email.trim().toLowerCase()!==row.email.toLowerCase())return fail(400,"NOT_CONFIRMED","The address is not the one of this account.");
   // The website must not lose its last administrator by one press.
   if(row.role==="admin")return fail(409,"IS_ADMIN","An administrator can't be deleted here.");
   await db.delete(user).where(eq(user.id,me));
   if(ownPicture(row.image))await removePicture(env,row.image!).catch(()=>{});
   return respond({ok:true});
  }
  if(path==="/api/v1/account/settings"&&method==="DELETE"){await db.delete(settingsCopies).where(eq(settingsCopies.userId,me));return respond({ok:true})}
  if(path==="/api/v1/account/keys"&&method==="POST"){
   let raw;try{raw=z.object({name:z.string().trim().min(1).max(60)}).strict().parse(await readJson(req,1024))}catch{return fail(400,"INVALID_BODY","Give the key a name.")}
   if(await count(env,"keys:"+me)>20)return fail(429,"RATE_LIMITED","Too many new keys. Try again later.");
   const bytes=crypto.getRandomValues(new Uint8Array(32)),key="dust_"+btoa(String.fromCharCode(...bytes)).replace(/\+/g,"-").replace(/\//g,"_").replace(/=+$/,"");
   const [{n}]=await db.select({n:sql<number>`count(*)::int`}).from(accessKeys).where(eq(accessKeys.userId,me));
   if(n>=KEYS)return fail(409,"TOO_MANY","Remove a key first. An account has "+KEYS+" at most.");
   const id=crypto.randomUUID();
   // Only its fingerprint is kept, so it can be read this one time.
   await db.insert(accessKeys).values({id,userId:me,name:raw.name,hash:await sha256(key)});
   return respond({id,name:raw.name,key},201);
  }
  if(path==="/api/v1/account/keys"&&method==="DELETE"){
   let raw;try{raw=z.object({id:z.uuid()}).strict().parse(await readJson(req,1024))}catch{return fail(400,"INVALID_BODY","Invalid key.")}
   const gone=await db.delete(accessKeys).where(and(eq(accessKeys.id,raw.id),eq(accessKeys.userId,me))).returning({id:accessKeys.id});
   if(gone.length)await db.delete(sessions).where(and(eq(sessions.userId,me),eq(sessions.userAgent,madeBy(raw.id))));
   return gone.length?respond({ok:true}):fail(404,"NOT_FOUND","Key not found.");
  }
  if(path==="/api/v1/account/picture"&&(method==="POST"||method==="DELETE")){
   const [before]=await db.select({image:user.image}).from(user).where(eq(user.id,me)).limit(1);let image:string|null=null;
   if(method==="POST"){
    if(!cloudOf(env))return fail(503,"PICTURES_NOT_CONFIGURED","Pictures can't be kept here yet.");
    if(await count(env,"picture:"+me)>5)return fail(429,"RATE_LIMITED","Too many pictures. Try again later.");
    let bytes;try{bytes=await readBytes(req,PICTURE_MOST)}catch{return fail(413,"TOO_LARGE","A picture may have 4 MB at most.")}
    const kept=await storePicture(env,bytes,"people");if(!kept)return fail(400,"NOT_A_PICTURE","Use a JPEG, PNG or WebP picture.");
    image=kept;
   }
   await db.update(user).set({image,updatedAt:new Date()}).where(eq(user.id,me));
   if(ownPicture(before.image))await removePicture(env,before.image!).catch(()=>{});
   return respond({image});
  }
  return fail(404,"NOT_FOUND","Endpoint not found.");
 }catch{return fail(503,"ACCOUNT_UNAVAILABLE","Accounts are temporarily unavailable.")}
}
