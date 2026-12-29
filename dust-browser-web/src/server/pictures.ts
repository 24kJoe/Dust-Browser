import type {Environment} from "./db/client";
import {ownPicture,type PictureFolder} from "../lib/pictures";
/** Vercel takes 4.5 MB in one request. */
export const PICTURE_MOST=4_000_000;
/** CLOUDINARY_URL is cloudinary://<key>:<secret>@<cloud>. It stays on the server: the browser only ever talks to this website. */
export function cloudOf(env:Environment){
 const m=/^cloudinary:\/\/(\d{6,20}):([A-Za-z0-9_-]{10,60})@([a-z0-9][a-z0-9_-]{1,60})\/?$/i.exec(typeof env.CLOUDINARY_URL==="string"?env.CLOUDINARY_URL.trim():"");
 return m&&{key:m[1],secret:m[2],cloud:m[3]};
}
/** What a file is, by its first bytes. Its name and what the sender says about it don't count, and SVG can hold scripts. */
export function pictureKind(b:Uint8Array){
 const at=(i:number,...x:number[])=>x.every((v,n)=>b[i+n]===v);
 if(b.length<16)return null;
 if(at(0,0xff,0xd8,0xff))return "image/jpeg";
 if(at(0,0x89,0x50,0x4e,0x47,0x0d,0x0a,0x1a,0x0a))return "image/png";
 if(at(0,0x52,0x49,0x46,0x46)&&at(8,0x57,0x45,0x42,0x50))return "image/webp";
 return null;
}
export async function sign(fields:Record<string,string>,secret:string){
 const text=Object.keys(fields).sort().map(k=>k+"="+fields[k]).join("&")+secret;
 return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-1",new TextEncoder().encode(text)))).map(x=>x.toString(16).padStart(2,"0")).join("");
}
async function send(env:Environment,what:"upload"|"destroy",fields:Record<string,string>,file?:Blob,fetcher:typeof fetch=fetch){
 const c=cloudOf(env);if(!c)throw new Error("Not configured");
 const all={...fields,timestamp:String(Math.floor(Date.now()/1000))},form=new FormData();
 for(const [k,v] of Object.entries(all))form.set(k,v);
 form.set("api_key",c.key);form.set("signature",await sign(all,c.secret));if(file)form.set("file",file,"picture");
 const r=await fetcher(`https://api.cloudinary.com/v1_1/${c.cloud}/image/${what}`,{method:"POST",body:form,signal:AbortSignal.timeout(25_000)});
 if(!r.ok)throw new Error("Cloudinary "+r.status);
}
/** Keeps a picture and gives its address here, or null when it is not one. It is drawn anew as WebP, which leaves out place and camera. */
export async function storePicture(env:Environment,bytes:Uint8Array,folder:PictureFolder,fetcher?:typeof fetch){
 const kind=pictureKind(bytes);if(!kind)return null;
 const id=crypto.randomUUID();
 await send(env,"upload",{public_id:`dust/${folder}/${id}`,format:"webp",transformation:folder==="people"?"c_fill,g_auto,h_256,w_256":"c_limit,h_1200,w_1600"},new Blob([bytes as BlobPart],{type:kind}),fetcher);
 return `/media/${folder}/${id}.webp`;
}
export async function removePicture(env:Environment,path:string,fetcher?:typeof fetch){
 if(ownPicture(path))await send(env,"destroy",{public_id:"dust"+path.slice("/media".length,-".webp".length),invalidate:"true"},undefined,fetcher);
}
/** Hands out an uploaded picture. Only addresses that this website made itself are asked for. */
export async function handlePicture(req:Request,env:Environment,fetcher:typeof fetch=fetch){
 const path=new URL(req.url).pathname,c=cloudOf(env),no=new Response("Not found",{status:404,headers:{"Cache-Control":"no-store","X-Content-Type-Options":"nosniff"}});
 if(!c||!ownPicture(path))return no;
 try{
  const r=await fetcher(`https://res.cloudinary.com/${c.cloud}/image/upload/dust${path.slice("/media".length)}`,{signal:AbortSignal.timeout(10_000),redirect:"error"});
  if(!r.ok||r.headers.get("content-type")!=="image/webp")return no;
  return new Response(r.body,{headers:{"Content-Type":"image/webp","Cache-Control":"public, max-age=86400, s-maxage=2592000","X-Content-Type-Options":"nosniff"}});
 }catch{return no}
}
