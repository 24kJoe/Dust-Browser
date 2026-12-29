import type {Environment} from "./db/client";
export const respond=(data:unknown,status=200)=>Response.json(data,{status,headers:{"Cache-Control":"no-store","X-Content-Type-Options":"nosniff"}});
export const fail=(status:number,code:string,message:string)=>respond({error:{code,message}},status);
export function originAllowed(req:Request,env:Environment){try{return req.headers.get("origin")===new URL(String(env.BETTER_AUTH_URL)).origin}catch{return false}}
/** Reads at most `max` bytes, whatever the sender says about the length. */
export async function readBytes(req:Request,max:number){
 const reader=req.body?.getReader();if(!reader)throw new Error("Missing body");
 const parts:Uint8Array[]=[];let size=0;
 while(true){const {value,done}=await reader.read();if(done)break;size+=value.byteLength;if(size>max){await reader.cancel();throw new Error("Body too large");}parts.push(value);}
 const all=new Uint8Array(size);let at=0;for(const p of parts){all.set(p,at);at+=p.byteLength}
 return all;
}
export async function readJson(req:Request,max:number){
 if(!req.headers.get("content-type")?.toLowerCase().startsWith("application/json"))throw new Error("Invalid content type");
 return JSON.parse(new TextDecoder().decode(await readBytes(req,max)));
}
export async function sha256(text:string){return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",new TextEncoder().encode(text)))).map(x=>x.toString(16).padStart(2,"0")).join("")}
