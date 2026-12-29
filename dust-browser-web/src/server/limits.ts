import {eq,sql} from "drizzle-orm";
import {database,type Environment} from "./db/client";
import {supportLimits} from "./db/schema";
export const hourNow=()=>Math.floor(Date.now()/3_600_000);
/** The first hour of today (UTC), so that a daily count lasts exactly one day. */
export const dayWindow=()=>Math.floor(Date.now()/86_400_000)*24;
/** Counts one use and says how many there are in this window. One statement, so uses at the same moment all count. */
export async function count(env:Environment,key:string,window=hourNow()){
 const [row]=await database(env).insert(supportLimits).values({key,window,count:1}).onConflictDoUpdate({target:supportLimits.key,set:{window,count:sql`case when ${supportLimits.window} = ${window} then ${supportLimits.count} + 1 else 1 end`}}).returning({count:supportLimits.count});
 return row.count;
}
export async function used(env:Environment,key:string,window:number){
 const [row]=await database(env).select().from(supportLimits).where(eq(supportLimits.key,key)).limit(1);
 return row?.window===window?row.count:0;
}
/** Gives one use back, when nothing came of it. */
export async function giveBack(env:Environment,key:string){
 await database(env).update(supportLimits).set({count:sql`greatest(${supportLimits.count} - 1, 0)`}).where(eq(supportLimits.key,key));
}
