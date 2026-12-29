import {and,desc,eq,sql} from "drizzle-orm";
import {z} from "zod";
import {database,authConfigured,type Environment} from "./db/client";
import {readMetricReport} from "./metrics";
import {createAuth,ADMIN_HOURS} from "./auth";
import {fail,originAllowed,readBytes,readJson,respond} from "./http";
import {count} from "./limits";
import {readProviders,wake} from "./ai";
import {readFeedback} from "./feedback";
import {cloudOf,PICTURE_MOST,storePicture} from "./pictures";
import {nextPath} from "../lib/next-path";
import {SIGNED_OUT} from "./enter";
import {readProblems} from "./problems";
import {clientAddress,limitKey as hourKey} from "./client-address";
import {posts,releases,user,tickets,supportLimits} from "./db/schema";
import {postSchema,releaseSchema,ticketSchema} from "../lib/cms";
const write=z.object({id:z.uuid().optional(),revision:z.number().int().positive().optional(),data:z.unknown()}).strict();
const visiblePost={id:posts.id,slug:posts.slug,category:posts.category,image:posts.image,title:posts.title,description:posts.description,paragraphs:posts.paragraphs,publishedAt:posts.publishedAt};
const visibleRelease={id:releases.id,version:releases.version,channel:releases.channel,title:releases.title,notes:releases.notes,publishedAt:releases.publishedAt};
export async function handleContent(req:Request,env:Environment){
 const path=new URL(req.url).pathname.replace(/\/$/,""),method=req.method;
 if(path==="/api/v1/content/support"&&method==="POST")return handleSupport(req,env);
 if(!["GET","HEAD"].includes(method))return fail(405,"METHOD_NOT_ALLOWED","Read-only endpoint.");
 if(!env.DATABASE_URL)return fail(503,"DATABASE_NOT_CONFIGURED","Content database is not configured.");
 try{
  const db=database(env);
  if(path==="/api/v1/content/posts")return respond({posts:await db.select(visiblePost).from(posts).where(eq(posts.status,"published")).orderBy(desc(posts.publishedAt)).limit(100)});
  const slug=path.match(/^\/api\/v1\/content\/posts\/([a-z0-9-]{3,100})$/)?.[1];
  if(slug){const [post]=await db.select(visiblePost).from(posts).where(and(eq(posts.slug,slug),eq(posts.status,"published"))).limit(1);return post?respond({post}):fail(404,"NOT_FOUND","Article not found.");}
  if(path==="/api/v1/content/releases")return respond({releases:await db.select(visibleRelease).from(releases).where(eq(releases.status,"published")).orderBy(desc(releases.publishedAt)).limit(100)});
  return fail(404,"NOT_FOUND","Endpoint not found.");
 }catch{return fail(503,"CONTENT_UNAVAILABLE","Content is temporarily unavailable.");}
}
const email=z.email().max(254),password=z.string().max(128);
/** Exactly what each of them needs. Anything more, such as a role, is refused before the library sees it. */
const authBodies:Record<string,z.ZodType<Record<string,unknown>>>={
 "/api/auth/sign-in/email":z.object({email,password}).strict(),
 "/api/auth/sign-up/email":z.object({name:z.string().trim().min(1).max(80),email,password:password.min(12)}).strict(),
 // The way back is made here, so that it can't lead to another website.
 "/api/auth/sign-in/social":z.object({provider:z.enum(["google","github"]),next:z.string().max(200).optional(),from:z.string().max(200).optional()}).strict().transform(b=>({provider:b.provider,callbackURL:nextPath(b.next),errorCallbackURL:/^\/(?:ar|es)\/sign-in$/.test(b.from??"")?b.from:"/sign-in"})),
 // The link in the letter is made here too. Only the language is chosen by the page.
 "/api/auth/request-password-reset":z.object({email,lang:z.enum(["en","ar","es"])}).strict().transform(b=>({email:b.email,redirectTo:(b.lang==="en"?"":"/"+b.lang)+"/reset-password"})),
 "/api/auth/reset-password":z.object({newPassword:password.min(12),token:z.string().min(10).max(100)}).strict(),
 "/api/auth/sign-out":z.object({}).strict(),
};
export async function handleAuth(req:Request,env:Environment){
 const path=new URL(req.url).pathname.replace(/\/$/,"");
 const allowed=(req.method==="POST"&&path in authBodies)||(req.method==="GET"&&["/api/auth/get-session","/api/auth/callback/google","/api/auth/callback/github"].includes(path));
 if(!allowed)return fail(404,"NOT_FOUND","Endpoint not found.");
 if(!authConfigured(env))return fail(503,"AUTH_NOT_CONFIGURED","Administration is not configured.");
 if(req.method==="POST"&&!originAllowed(req,env))return fail(403,"ORIGIN_DENIED","Request origin is not permitted.");
 try{
  if(req.method==="POST"){let data;try{data=authBodies[path].parse(await readJson(req,4096))}catch{return fail(400,"INVALID_BODY","Invalid request.");}const headers=new Headers(req.headers);headers.delete("content-length");req=new Request(req.url,{method:req.method,headers,body:JSON.stringify(data)});}
  const response=await createAuth(env).handler(req);
  const headers=new Headers(response.headers);headers.set("Cache-Control","no-store");
  if(path==="/api/auth/sign-out"&&response.ok)headers.append("Set-Cookie",SIGNED_OUT);
  return new Response(response.body,{status:response.status,headers});
 }catch{return fail(503,"AUTH_UNAVAILABLE","Authentication is temporarily unavailable.");}
}
export async function handleAdmin(req:Request,env:Environment){
 if(!authConfigured(env))return fail(503,"ADMIN_NOT_CONFIGURED","Configure Neon and Better Auth before signing in.");
 const path=new URL(req.url).pathname.replace(/\/$/,""),method=req.method;
 if(!["GET","POST","PATCH","DELETE"].includes(method))return fail(405,"METHOD_NOT_ALLOWED","Method not allowed.");
 if(method!=="GET"&&!originAllowed(req,env))return fail(403,"ORIGIN_DENIED","Request origin is not permitted.");
 try{
  const db=database(env),auth=createAuth(env);
  const session=await auth.api.getSession({headers:req.headers});
  if(!session)return fail(401,"UNAUTHENTICATED","Sign in first.");
  const [admin]=await db.select({id:user.id,email:user.email,name:user.name,role:user.role}).from(user).where(eq(user.id,session.user.id)).limit(1);
  if(admin?.role!=="admin")return fail(403,"FORBIDDEN","Administrator access required.");
  if(Date.now()-new Date(session.session.createdAt).getTime()>ADMIN_HOURS*3_600_000)return fail(401,"SIGN_IN_AGAIN","Sign in again to open the administration.");
  if(path==="/api/admin/ai"){
   if(method==="GET")return respond(await readProviders(env));
   if(method!=="POST")return fail(405,"METHOD_NOT_ALLOWED","Method not allowed.");
   const item=z.object({id:z.string().regex(/^[a-z]{2,20}$/)}).strict().safeParse(await readJson(req,1024).catch(()=>null));if(!item.success)return fail(400,"INVALID_BODY","Invalid service.");
   await wake(env,item.data.id);return respond(await readProviders(env));
  }
  if(path==="/api/admin/feedback"&&method==="GET")return respond(await readFeedback(env));
  if(path==="/api/admin/pictures"&&method==="POST"){
   if(!cloudOf(env))return fail(503,"PICTURES_NOT_CONFIGURED","Set CLOUDINARY_URL on the server first.");
   if(await count(env,"picture:"+admin.id)>40)return fail(429,"RATE_LIMITED","Too many pictures. Try again later.");
   let bytes;try{bytes=await readBytes(req,PICTURE_MOST)}catch{return fail(413,"TOO_LARGE","A picture may have 4 MB at most.")}
   const image=await storePicture(env,bytes,"covers");return image?respond({image},201):fail(400,"NOT_A_PICTURE","Use a JPEG, PNG or WebP picture.");
  }
  if(path==="/api/admin/metrics"&&method==="GET"){
   const days=Number(new URL(req.url).searchParams.get("days")||30);
   if(![7,30,90].includes(days))return fail(400,"INVALID_RANGE","Choose 7, 30 or 90 days.");
   return respond(await readMetricReport(env,days));
  }
  if(path==="/api/admin/problems"&&method==="GET"){
   const days=Number(new URL(req.url).searchParams.get("days")||30);
   if(![7,30,90].includes(days))return fail(400,"INVALID_RANGE","Choose 7, 30 or 90 days.");
   return respond(await readProblems(env,days));
  }
  if(path==="/api/admin/session"&&method==="GET")return respond({user:{id:admin.id,name:admin.name,email:admin.email}});
  if(path==="/api/admin/tickets"){
   if(method==="GET")return respond({items:await db.select().from(tickets).orderBy(desc(tickets.createdAt)).limit(500)});
   if(method!=="PATCH")return fail(405,"METHOD_NOT_ALLOWED","Method not allowed.");
   let raw;try{raw=await readJson(req,4096)}catch{return fail(400,"INVALID_BODY","Invalid request.");}
   const item=z.object({id:z.uuid(),status:z.enum(["open","reviewing","resolved"])}).strict().safeParse(raw);if(!item.success)return fail(400,"INVALID_BODY","Invalid ticket.");
   const [updated]=await db.update(tickets).set({status:item.data.status,updatedAt:new Date()}).where(eq(tickets.id,item.data.id)).returning();
   return updated?respond({item:updated}):fail(404,"NOT_FOUND","Ticket not found.");
  }
  const isPost=path==="/api/admin/posts",isRelease=path==="/api/admin/releases";
  if(!isPost&&!isRelease)return fail(404,"NOT_FOUND","Endpoint not found.");
  const table=isPost?posts:releases;
  if(method==="GET")return respond({items:await db.select().from(table).orderBy(desc(table.updatedAt)).limit(500)});
  let raw;try{raw=await readJson(req,600_000)}catch{return fail(400,"INVALID_BODY","Invalid or excessive request body.");}
  if(method==="DELETE"){
   const parsed=z.object({id:z.uuid(),revision:z.number().int().positive()}).strict().safeParse(raw);
   if(!parsed.success)return fail(400,"INVALID_BODY","Invalid record.");
   const removed=await db.delete(table).where(and(eq(table.id,parsed.data.id),eq(table.revision,parsed.data.revision),eq(table.status,"draft"))).returning({id:table.id});
   return removed.length?respond({ok:true}):fail(409,"CONFLICT","Only an unchanged draft can be deleted.");
  }
  const parsed=write.safeParse(raw);
  if(!parsed.success||method==="PATCH"&&(!parsed.data.id||!parsed.data.revision)||method==="POST"&&(parsed.data.id||parsed.data.revision))return fail(400,"INVALID_BODY","Invalid record.");
  const data=isPost?postSchema.safeParse(parsed.data.data):releaseSchema.safeParse(parsed.data.data);
  if(!data.success)return fail(400,"VALIDATION_ERROR",data.error.issues.map(i=>i.path.join(".")+": "+i.message).slice(0,5).join("; "));
  const now=new Date(),id=parsed.data.id??crypto.randomUUID();
  // Avoid casting the table union into the other table's insert shape.
  if(isPost){
   const input=postSchema.parse(parsed.data.data);
   if(method==="POST"){const [item]=await db.insert(posts).values({...input,id,publishedAt:input.status==="published"?now:null}).returning();return respond({item},201);}
   const [item]=await db.update(posts).set({...input,updatedAt:now,revision:sql`${posts.revision} + 1`,publishedAt:input.status==="published"?sql`coalesce(${posts.publishedAt}, now())`:null}).where(and(eq(posts.id,id),eq(posts.revision,parsed.data.revision!))).returning();
   return item?respond({item}):fail(409,"CONFLICT","Record changed. Reload and try again.");
  }
  const input=releaseSchema.parse(parsed.data.data);
  if(method==="POST"){const [item]=await db.insert(releases).values({...input,id,publishedAt:input.status==="published"?now:null}).returning();return respond({item},201);}
  const [item]=await db.update(releases).set({...input,updatedAt:now,revision:sql`${releases.revision} + 1`,publishedAt:input.status==="published"?sql`coalesce(${releases.publishedAt}, now())`:null}).where(and(eq(releases.id,id),eq(releases.revision,parsed.data.revision!))).returning();
  return item?respond({item}):fail(409,"CONFLICT","Record changed. Reload and try again.");
 }catch(e){if((e as {cause?:{code?:string};code?:string})?.cause?.code==="23505"||(e as {code?:string})?.code==="23505")return fail(409,"ALREADY_EXISTS","A record with this slug or version already exists.");return fail(503,"ADMIN_UNAVAILABLE","Administration is temporarily unavailable.");}
}

async function handleSupport(req:Request,env:Environment){
 if(!authConfigured(env))return fail(503,"SUPPORT_NOT_CONFIGURED","Support inbox is not configured.");
 if(!originAllowed(req,env))return fail(403,"ORIGIN_DENIED","Request origin is not permitted.");
 let raw;try{raw=await readJson(req,20000)}catch{return fail(400,"INVALID_BODY","Invalid or excessive request body.");}
 const result=ticketSchema.safeParse(raw);if(!result.success)return fail(400,"INVALID_BODY","Check the report fields and consent.");
 try{
  const db=database(env),window=Math.floor(Date.now()/3600000),key=await hourKey(env,"support",clientAddress(req,env),window);
  // Concurrent increments are atomic. A global limit also covers missing or rotating IPs.
  for(const [limitKey,max] of [[key,5],["global",100]] as const){
   const [counter]=await db.insert(supportLimits).values({key:limitKey,window,count:1}).onConflictDoUpdate({target:supportLimits.key,set:{window,count:sql`case when ${supportLimits.window} = ${window} then ${supportLimits.count} + 1 else 1 end`}}).returning({count:supportLimits.count});
   if(counter.count>max)return fail(429,"RATE_LIMITED","Too many reports. Try again later.");
  }
  const {kind,title,description,email,os,version}=result.data,id=crypto.randomUUID();
  await db.insert(tickets).values({id,kind,title,description,email:email||null,os:os||null,version:version||null});
  return respond({id},201);
 }catch{return fail(503,"SUPPORT_UNAVAILABLE","Support inbox is temporarily unavailable.");}
}
