import {betterAuth} from "better-auth/minimal";
import {drizzleAdapter} from "better-auth/adapters/drizzle";
import {after} from "next/server";
import {eq} from "drizzle-orm";
import {database,authConfigured,type Environment} from "./db/client";
import {authSchema,accessKeys,session,user} from "./db/schema";
import {canMail,resetLetter,resetLink,sendMail} from "./mail";
import {count} from "./limits";
import {sha256} from "./http";
const pair=(env:Environment,name:string)=>{const clientId=String(env[name+"_CLIENT_ID"]??"").trim(),clientSecret=String(env[name+"_CLIENT_SECRET"]??"").trim();return clientId&&clientSecret?{clientId,clientSecret}:undefined};
/** Which buttons the sign-in page has: only those that work. */
export const offered=(env:Environment)=>({google:!!pair(env,"GOOGLE"),github:!!pair(env,"GITHUB")});
/** Goes on after the answer was sent, so that the answer takes equally long for an address nobody has. */
const later=(work:Promise<unknown>)=>{const quiet=work.catch(e=>console.error("mail",e instanceof Error?e.message:""));try{after(quiet)}catch{/* Outside of a request, as in tests, it simply runs. */}};
/** A session lasts two weeks, but the administration asks to sign in again after this. */
export const ADMIN_HOURS=12;
export function createAuth(env:Environment){
 if(!authConfigured(env))throw new Error("Authentication not configured");
 const baseURL=new URL(String(env.BETTER_AUTH_URL)).origin,google=pair(env,"GOOGLE"),github=pair(env,"GITHUB");
 // The picture there stays there: showing it would tell Google or GitHub about every visit.
 const mapProfileToUser=()=>({image:undefined});
 return betterAuth({
  database:drizzleAdapter(database(env),{provider:"pg",schema:authSchema,transaction:false}),
  baseURL,secret:String(env.BETTER_AUTH_SECRET),trustedOrigins:[baseURL],
  emailAndPassword:{enabled:true,minPasswordLength:12,maxPasswordLength:128,resetPasswordTokenExpiresIn:3600,
   ...(canMail(env)&&{sendResetPassword:async({user:who,url,token}:{user:{id:string;email:string},url:string,token:string})=>{
    // Whoever runs the website has a way of their own (npm run admin:rotate). A mailbox must not open the administration.
    const [row]=await database(env).select({role:user.role}).from(user).where(eq(user.id,who.id)).limit(1);
    if(!row||row.role==="admin"||await count(env,"reset:"+await sha256(who.email))>3)return;
    const lang=/^\/(ar|es)\//.exec(new URL(url).searchParams.get("callbackURL")??"")?.[1] as "ar"|"es"|undefined;
    await sendMail(env,who.email,resetLetter(resetLink(baseURL,lang??"en",token),lang??"en"));
   }}),
   // A new password is what people choose when somebody else got in. So everybody is out, and so is every connected Dust.
   onPasswordReset:async({user:who}:{user:{id:string}})=>{const db=database(env);await db.delete(session).where(eq(session.userId,who.id));await db.delete(accessKeys).where(eq(accessKeys.userId,who.id))}},
  socialProviders:{...(google&&{google:{...google,prompt:"select_account" as const,mapProfileToUser}}),...(github&&{github:{...github,mapProfileToUser}})},
  // Google or GitHub only open an account with the same address if that address was confirmed here too. Otherwise somebody could wait in it.
  account:{encryptOAuthTokens:true,accountLinking:{enabled:true,trustedProviders:[],allowDifferentEmails:false}},
  // The role can't be sent along: it is not a field of the sign-up, and only the database can change it.
  session:{expiresIn:60*60*24*14,updateAge:60*60*24,cookieCache:{enabled:false}},
  rateLimit:{enabled:true,storage:"database",window:60,max:60,customRules:{"/sign-in/email":{window:60,max:5},"/sign-up/email":{window:3600,max:5},"/sign-in/social":{window:60,max:10},"/request-password-reset":{window:900,max:5},"/reset-password":{window:900,max:10}}},
  onAPIError:{errorURL:baseURL+"/sign-in"},
  advanced:{backgroundTasks:{handler:later},useSecureCookies:baseURL.startsWith("https:"),ipAddress:{ipAddressHeaders:env.VERCEL?["x-real-ip"]:["cf-connecting-ip"]}},
  telemetry:{enabled:false},
  logger:{disabled:true}
 });
}
