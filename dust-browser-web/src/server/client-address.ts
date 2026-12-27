import type {Environment} from "./db/client";
/** The address a limit is counted for. Only a header that the host itself writes counts: a visitor can send any of the others. */
export function clientAddress(req:Request,env:Environment){
 return (env.VERCEL?req.headers.get("x-real-ip"):req.headers.get("cf-connecting-ip"))||"unknown";
}
/** Counts one use in this hour. The address is only kept as a keyed hash that also depends on the hour, so it says nothing later. */
export async function limitKey(env:Environment,what:string,address:string,window:number){
 const hash=await crypto.subtle.digest("SHA-256",new TextEncoder().encode([String(env.BETTER_AUTH_SECRET),what,address,window].join("|")));
 return Array.from(new Uint8Array(hash)).map(x=>x.toString(16).padStart(2,"0")).join("");
}
