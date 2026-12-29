import {and,eq,lt} from "drizzle-orm";
import {makeSignature} from "better-auth/crypto";
import {database,type Environment} from "./db/client";
import {accessKeys,session} from "./db/schema";
import {createAuth} from "./auth";
import {fail,respond,sha256} from "./http";
import {count} from "./limits";
const DAYS=14;
/** How a session is marked that a connected Dust asked for. It ends together with the key. */
export const madeBy=(key:string)=>"Dust "+key;
/** What says that somebody signed out on purpose. Dust leaves them out for these minutes. */
export const SIGNED_OUT="dust_out=1; Path=/; Max-Age=600; SameSite=Lax";
/** Dust shows the key of its account and gets a session for the browser it runs, so that nobody signs in twice. */
export async function handleEnter(req:Request,env:Environment){
 if(req.method!=="POST")return fail(405,"METHOD_NOT_ALLOWED","Use POST.");
 // Pages can't take this way: a browser always says where a page's request comes from.
 if(req.headers.has("origin")||req.headers.has("sec-fetch-site"))return fail(403,"NOT_FOR_PAGES","Only Dust itself may ask for this.");
 try{
  const key=/^Bearer (dust_[A-Za-z0-9_-]{43})$/.exec(req.headers.get("authorization")??"")?.[1];if(!key)return fail(401,"UNAUTHENTICATED","This key is not valid.");
  const db=database(env),[row]=await db.select({id:accessKeys.id,who:accessKeys.userId}).from(accessKeys).where(eq(accessKeys.hash,await sha256(key))).limit(1);
  if(!row)return fail(401,"UNAUTHENTICATED","This key is not valid.");
  if(await count(env,"enter:"+row.id)>30)return fail(429,"RATE_LIMITED","Too many sessions. Try again later.");
  const now=new Date(),expiresAt=new Date(now.getTime()+DAYS*86_400_000),bytes=crypto.getRandomValues(new Uint8Array(32)),token=Buffer.from(bytes).toString("base64url");
  await db.delete(session).where(and(eq(session.userId,row.who),lt(session.expiresAt,now)));
  // As old as can be: the administration and everything else that wants a fresh sign-in still asks for one.
  await db.insert(session).values({id:crypto.randomUUID(),token,userId:row.who,expiresAt,createdAt:new Date(0),updatedAt:now,userAgent:madeBy(row.id)});
  const {authCookies,secret}=await createAuth(env).$context;
  return respond({name:authCookies.sessionToken.name,value:encodeURIComponent(token+"."+await makeSignature(token,secret)),expires:Math.floor(expiresAt.getTime()/1000)});
 }catch{return fail(503,"ACCOUNT_UNAVAILABLE","Accounts are temporarily unavailable.")}
}
