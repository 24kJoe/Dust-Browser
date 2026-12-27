import {neon} from "@neondatabase/serverless";
import {drizzle} from "drizzle-orm/neon-http";
import * as schema from "./schema";
export type Environment=Record<string,unknown>;
export function database(env:Environment){
 const url=env.DATABASE_URL;
 if(typeof url!=="string"||!url.trim())throw new Error("Database not configured");
 return drizzle(neon(url),{schema});
}
export function authConfigured(env:Environment):boolean{
 try {
  const url=new URL(String(env.BETTER_AUTH_URL));
  return !!env.DATABASE_URL&&typeof env.BETTER_AUTH_SECRET==="string"&&env.BETTER_AUTH_SECRET.length>=32&&(url.protocol==="https:"||(url.protocol==="http:"&&["localhost","127.0.0.1"].includes(url.hostname)));
 }catch{return false;}
}
