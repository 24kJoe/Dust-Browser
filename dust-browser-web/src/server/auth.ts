import {betterAuth} from "better-auth/minimal";
import {drizzleAdapter} from "better-auth/adapters/drizzle";
import {database,authConfigured,type Environment} from "./db/client";
import {authSchema} from "./db/schema";
export function createAuth(env:Environment){
 if(!authConfigured(env))throw new Error("Authentication not configured");
 const baseURL=new URL(String(env.BETTER_AUTH_URL)).origin;
 return betterAuth({
  database:drizzleAdapter(database(env),{provider:"pg",schema:authSchema,transaction:false}),
  baseURL,secret:String(env.BETTER_AUTH_SECRET),trustedOrigins:[baseURL],
  emailAndPassword:{enabled:true,disableSignUp:true,minPasswordLength:12,maxPasswordLength:128},
  session:{expiresIn:60*60*8,updateAge:60*60,cookieCache:{enabled:false}},
  rateLimit:{enabled:true,storage:"database",window:60,max:60,customRules:{"/sign-in/email":{window:60,max:5}}},
  advanced:{useSecureCookies:baseURL.startsWith("https:"),ipAddress:{ipAddressHeaders:env.VERCEL?["x-real-ip"]:["cf-connecting-ip"]}},
  telemetry:{enabled:false},
  logger:{disabled:true}
 });
}
