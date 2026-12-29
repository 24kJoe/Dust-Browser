import {handleMetricReport,recordMetric,optedIn,privacySignal,speculative} from "./metrics.ts";
import {handleProblem} from "./problems.ts";
import { z } from "zod";
import semver from "semver";
import desktopInfo from "../lib/project-data.json" with {type:"json"};
// Installers that are part of this site, in public/downloads. Written by `node shipping/site.mjs` in the browser project.
import hosted from "../lib/hosted-releases.json" with {type:"json"};
// The Mac's installer lies at GitHub. It is never part of the list above, which Dust on Windows updates from.
import mac from "../lib/mac-release.json" with {type:"json"};
const REPO="24kJoe/Dust-Browser";
const channel=z.enum(["stable","beta","nightly"]);
const platform=z.enum(["windows","macos","linux"]);
const arch=z.enum(["x64","arm64"]);
const version=z.string().max(60).refine(v=>semver.valid(v)===v);
const updateQuery=z.object({version,platform,arch,channel});
const artifact=z.object({version,platform,arch,channel,url:z.url(),name:z.string().max(200).optional(),title:z.string().max(200).optional(),notes:z.string().max(24000).optional(),sha256:z.string().regex(/^[a-f0-9]{64}$/i),size:z.number().int().positive(),publishedAt:z.iso.datetime(),notesUrl:z.url().optional()});
const signedPayload=z.object({schema:z.literal(1),sequence:z.number().int().nonnegative(),expiresAt:z.iso.datetime(),artifacts:z.array(artifact).max(200)});
const envelope=z.object({payload:z.string().max(500000),signature:z.string().max(2000)});
let releaseCache=null;
let releaseInflight=null;
const response=(data,status=200,extra={})=>Response.json(data,{status,headers:{"Cache-Control":status===200?"public, max-age=60":"no-store","X-Content-Type-Options":"nosniff",...extra}});
const error=(status,code,message)=>response({error:{code,message}},status);
const config=(env,key)=>typeof env?.[key]==="string"?env[key]:undefined;
const githubRepo=(env)=>{const repo=config(env,"DUST_RELEASE_REPOSITORY")||REPO;return /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(repo)?repo:REPO};
const validUrl=(url,repo)=>{try{const u=new URL(url);return u.protocol==="https:"&&u.hostname==="github.com"&&u.pathname.toLowerCase().startsWith("/"+repo.toLowerCase()+"/releases/")&&!u.username&&!u.password;}catch{return false}};
function approvedDownloadUrl(url,env,repo){
 if(validUrl(url,repo))return true;
 const origin=config(env,"DUST_DOWNLOAD_ORIGIN");
 if(!origin)return false;
 try{const expected=new URL(origin),u=new URL(url);return expected.protocol==="https:"&&expected.pathname==="/"&&!expected.username&&!expected.password&&u.protocol==="https:"&&u.origin===expected.origin&&!u.username&&!u.password;}catch{return false}
}
export function normalizeRelease(raw,repo=REPO){
 if(!raw||raw.draft||typeof raw.tag_name!=="string"||typeof raw.published_at!=="string"||!Number.isFinite(Date.parse(raw.published_at)))return null;
 const tag=raw.tag_name.replace(/^v/,""),v=semver.valid(tag);if(!v||!validUrl(raw.html_url,repo))return null;
 const c=/nightly|dev|snapshot/i.test(v)?"nightly":raw.prerelease||semver.prerelease(v)?"beta":"stable";
 const assets=Array.isArray(raw.assets)?raw.assets.filter(a=>a&&typeof a.name==="string"&&validUrl(a.browser_download_url,repo)&&Number.isSafeInteger(a.size)&&a.size>0).map(a=>{
 const n=a.name.toLowerCase();
 const platform=/\.exe$|\.msi$|windows|win32|win64/.test(n)?"windows":/\.dmg$|\.pkg$|macos|darwin/.test(n)?"macos":/\.appimage$|\.deb$|\.rpm$|linux/.test(n)?"linux":null;
 const arch=/arm64|aarch64/.test(n)?"arm64":/x64|x86_64|amd64|win64/.test(n)?"x64":null;
 return {name:a.name.slice(0,200),url:a.browser_download_url,size:a.size,sha256:typeof a.digest==="string"&&/^sha256:[a-f0-9]{64}$/i.test(a.digest)?a.digest.slice(7):null,platform,arch}
 }):[];
 return {version:v,channel:c,title:typeof raw.name==="string"?raw.name.slice(0,200):"Dust "+v,publishedAt:raw.published_at,notes:typeof raw.body==="string"?raw.body.slice(0,24000):"",url:raw.html_url,assets};
}
export async function getReleases(env={},fetcher=fetch){
 // If an owner configures the signed distribution feed, it becomes authoritative.
 // Do not fall back to public GitHub data if validation of that feed fails.
 if(config(env,"DUST_UPDATE_MANIFEST_URL")||config(env,"DUST_UPDATE_PUBLIC_KEY")){
  const {data}=await getSignedManifest(env,fetcher);return releasesFromManifest(data.artifacts);
 }
 const repo=githubRepo(env);
 if(releaseCache&&releaseCache.repo===repo&&Date.now()-releaseCache.at<180000)return releaseCache.data;
 if(releaseInflight?.repo===repo)return releaseInflight.promise;
 const promise=(async()=>{
 const headers={"Accept":"application/vnd.github+json","User-Agent":"Dust-Release-Service","X-GitHub-Api-Version":"2022-11-28"};
 // Never authenticate the public release feed against a private repository.
 // Published files for a private project come from the independently signed distribution manifest.
 if(releaseCache?.repo===repo&&releaseCache.etag)headers["If-None-Match"]=releaseCache.etag;
 const r=await fetcher("https://api.github.com/repos/"+repo+"/releases?per_page=100",{headers,signal:AbortSignal.timeout(8000)});
 if(r.status===304&&releaseCache?.repo===repo){releaseCache.at=Date.now();return releaseCache.data}
 if(!r.ok)throw Error("Release source unavailable");
 const body=await r.json();if(!Array.isArray(body))throw Error("Invalid release response");
 const data=body.map(x=>normalizeRelease(x,repo)).filter(Boolean).sort((a,b)=>semver.rcompare(a.version,b.version));
 releaseCache={repo,data,at:Date.now(),etag:r.headers.get("etag")};return data;
 })();releaseInflight={repo,promise};
 try{return await promise;}finally{if(releaseInflight?.promise===promise)releaseInflight=null}
}
export function releasesFromManifest(artifacts){
 const releases=new Map();
 for(const a of artifacts){
  let release=releases.get(a.version+"|"+a.channel);
  if(!release){release={version:a.version,channel:a.channel,title:a.title||"Dust "+a.version,publishedAt:a.publishedAt,notes:a.notes||"",url:"/releases",assets:[]};releases.set(a.version+"|"+a.channel,release)}
  const basename=new URL(a.url).pathname.split("/").pop()||"Dust";
  release.assets.push({name:a.name||basename,url:a.url,size:a.size,sha256:a.sha256,platform:a.platform,arch:a.arch});
 }
 return [...releases.values()].sort((a,b)=>semver.rcompare(a.version,b.version));
}
/** A file of this site has a path instead of an address. */
const isHosted=url=>/^\/downloads\/[0-9A-Za-z.-]+\/[A-Za-z0-9_.-]+$/.test(url)&&!url.includes("..");
export function hostedReleases(list=hosted){
 return list.map(r=>({version:r.version,channel:r.channel,title:"Dust "+r.version,publishedAt:r.publishedAt,notes:r.notes||"",url:"/whats-new",
  assets:r.files.map(f=>({name:f.name,url:"/downloads/"+r.version+"/"+f.name,size:f.size,sha256:f.sha256,platform:f.platform,arch:f.arch}))}));
}
/** GitHub is only an addition here, so nobody waits long for it, and after a failure it is left alone for a while. */
let quietUntil=0;
/** What this site hosts itself, together with what is on GitHub. One of them is enough, so a problem at GitHub never takes the download away. */
export async function allReleases(env={},fetcher=fetch,list=hosted){
 if(config(env,"DUST_UPDATE_MANIFEST_URL")||config(env,"DUST_UPDATE_PUBLIC_KEY"))return getReleases(env,fetcher);
 const own=hostedReleases(list);let more=[];
 const real=fetcher===fetch;let clock;
 if(!own.length||!real||Date.now()>=quietUntil)try{
  const asked=getReleases(env,fetcher);
  if(own.length){asked.catch(()=>{if(real)quietUntil=Date.now()+180000});more=await Promise.race([asked,new Promise(done=>{clock=setTimeout(done,1200,[])})])}else more=await asked;
 }catch(e){if(!own.length)throw e}finally{clearTimeout(clock)}
 const has=new Set(own.filter(r=>r.assets.length).map(r=>r.version));
 return [...own.filter(r=>r.assets.length||!more.some(m=>m.version===r.version)),...more.filter(r=>!has.has(r.version))].sort((a,b)=>semver.rcompare(a.version,b.version));
}
/** The same shape as GitHub's list, because that is what Dust reads. Dust trusts only the signature in dust-update.sig, never this list. */
export function updateFeed(origin,list=hosted){
 // Only Dust on Windows reads this, so nothing for another system may ever be in it.
 return list.map(r=>({...r,files:r.files.filter(f=>f.platform==="windows")})).filter(r=>r.files.length).map(r=>({tag_name:"v"+r.version,draft:false,prerelease:r.channel!=="stable",published_at:r.publishedAt,
  assets:[...r.files.map(f=>f.name),"dust-update.json","dust-update.sig"].map(name=>({name,browser_download_url:origin+"/downloads/"+r.version+"/"+name}))}));
}
const originOf=(env,url)=>{try{const u=new URL(config(env,"DUST_SITE_URL")||url.origin);return u.origin}catch{return url.origin}};
export function selectUpdate(artifacts,query){return artifacts.filter(a=>a.platform===query.platform&&a.arch===query.arch&&a.channel===query.channel&&semver.gt(a.version,query.version)).sort((a,b)=>semver.rcompare(a.version,b.version))[0]||null}
function fromB64(v){return Uint8Array.from(atob(v),c=>c.charCodeAt(0))}
async function getSignedManifest(env,fetcher=fetch){
 const url=config(env,"DUST_UPDATE_MANIFEST_URL"),key=config(env,"DUST_UPDATE_PUBLIC_KEY");
 if(!url||!key)throw Error("NOT_CONFIGURED");
 const u=new URL(url);if(u.protocol!=="https:"||u.username||u.password)throw Error("INVALID_URL");
 const r=await fetcher(u,{signal:AbortSignal.timeout(8000),redirect:"error",headers:{Accept:"application/json"}});
 if(!r.ok)throw Error("UNAVAILABLE");
 const raw=await r.text();if(raw.length>700000)throw Error("MANIFEST_TOO_LARGE");
 const e=envelope.parse(JSON.parse(raw));const payload=fromB64(e.payload);
 const pub=await crypto.subtle.importKey("spki",fromB64(key),{name:"Ed25519"},false,["verify"]);
 if(!await crypto.subtle.verify("Ed25519",pub,fromB64(e.signature),payload))throw Error("INVALID_SIGNATURE");
 const data=signedPayload.parse(JSON.parse(new TextDecoder().decode(payload)));
 if(Date.parse(data.expiresAt)<=Date.now())throw Error("EXPIRED");
 const repo=githubRepo(env);if(data.artifacts.some(a=>!approvedDownloadUrl(a.url,env,repo)||a.notesUrl&&!approvedDownloadUrl(a.notesUrl,env,repo)))throw Error("INVALID_ARTIFACT_URL");
 return {envelope:e,data};
}
export async function handleApi(req,env={},releasesHere=hosted,macHere=mac){
 const url=new URL(req.url),path=url.pathname.replace(/\/$/,"");
 if(path==="/api/v1/problems")return handleProblem(req,env);
 if(path==="/api/v1/metrics/report")return handleMetricReport(req,env);
 if(!["GET","HEAD"].includes(req.method))return error(405,"METHOD_NOT_ALLOWED","Only GET and HEAD are supported.");
 if(path==="/api/v1/health")return response({status:"ok",apiVersion:1,updatesConfigured:!!(config(env,"DUST_UPDATE_MANIFEST_URL")&&config(env,"DUST_UPDATE_PUBLIC_KEY")),hostedReleases:releasesHere.length},200,{"Cache-Control":"no-store"});
 if(path==="/api/v1/product")return response({product:"Dust Browser",...desktopInfo});
 if(path==="/api/v1/compatibility")return response({platforms:[{platform:"windows",minimumOS:"Windows 11",runtime:"WebView2",architectures:"Only as declared by published artifacts"},...(macHere?[{platform:"macos",minimumOS:"macOS 13",runtime:"Chromium",architectures:"arm64"}]:[])]});
 if(path==="/api/v1/updates/feed")return response(updateFeed(originOf(env,url),releasesHere));
 if(path==="/api/v1/updates/check"||path==="/api/v1/updates/manifest"){
 let query=null;
 if(path.endsWith("/check")){query=updateQuery.safeParse(Object.fromEntries(url.searchParams));if(!query.success)return error(400,"INVALID_PARAMETERS","Use a semantic version, windows/macos/linux, x64/arm64, and stable/beta/nightly.");}
 if(query&&releasesHere.length&&!config(env,"DUST_UPDATE_MANIFEST_URL")&&!config(env,"DUST_UPDATE_PUBLIC_KEY")){
  // The installer is hosted here, beside the maker's signature (ECDSA P-256) that Dust checks itself.
  const origin=originOf(env,url),list=releasesHere.flatMap(r=>r.files.map(f=>({...f,version:r.version,channel:r.channel,publishedAt:r.publishedAt,url:origin+"/downloads/"+r.version+"/"+f.name,manifestUrl:origin+"/downloads/"+r.version+"/dust-update.json",signatureUrl:origin+"/downloads/"+r.version+"/dust-update.sig"})));
  const update=selectUpdate(list,query.data);
  if(req.method==="GET"&&optedIn(req)){await recordMetric(env,"update_check",query.data.platform,query.data.channel);if(update)await recordMetric(env,"update_available",query.data.platform,query.data.channel);}
  return response({currentVersion:query.data.version,available:!!update,update},200,{"Cache-Control":"no-store"});
 }
 try{const {envelope,data}=await getSignedManifest(env);if(query){const update=selectUpdate(data.artifacts,query.data);if(req.method==="GET"&&optedIn(req)){await recordMetric(env,"update_check",query.data.platform,query.data.channel);if(update)await recordMetric(env,"update_available",query.data.platform,query.data.channel);}return response({currentVersion:query.data.version,available:!!update,update,manifest:envelope,expiresAt:data.expiresAt,sequence:data.sequence},200,{"Cache-Control":"no-store"})}return response(envelope,200,{"Cache-Control":"no-store"})}
 catch(e){return error(503,e instanceof Error&&e.message==="NOT_CONFIGURED"?"UPDATES_NOT_CONFIGURED":"UPDATE_METADATA_UNAVAILABLE","Authenticated update metadata is not available. Do not install updates.")}
 }
 if(path==="/api/v1/downloads/mac"){
  if(!macHere||!validUrl(macHere.url,REPO))return error(404,"DOWNLOAD_NOT_FOUND","There is no Dust for the Mac yet.");
  if(req.method==="GET"&&url.searchParams.get("measure")!=="0"&&!privacySignal(req)&&!speculative(req))await recordMetric(env,"download_requested","macos",macHere.test?"beta":"stable");
  return new Response(null,{status:302,headers:{Location:macHere.url,"Cache-Control":"no-store","Referrer-Policy":"no-referrer","X-Content-Type-Options":"nosniff"}});
 }
 if(path==="/api/v1/downloads/start"){
  const parsed=z.object({version,channel,asset:z.string().min(1).max(200)}).safeParse(Object.fromEntries(url.searchParams));
  if(!parsed.success)return error(400,"INVALID_DOWNLOAD","Select a published release asset.");
  try{
   const releases=await allReleases(env,fetch,releasesHere);const release=releases.find(r=>r.version===parsed.data.version&&r.channel===parsed.data.channel);
   const item=release?.assets.find(a=>a.name===parsed.data.asset);
   if(!item||!isHosted(item.url)&&!approvedDownloadUrl(item.url,env,githubRepo(env)))return error(404,"DOWNLOAD_NOT_FOUND","Published asset not found.");
   if(req.method==="GET"&&!privacySignal(req)&&!speculative(req))await recordMetric(env,"download_requested",item.platform,release.channel);
   return new Response(null,{status:302,headers:{Location:item.url,"Cache-Control":"no-store","Referrer-Policy":"no-referrer","X-Content-Type-Options":"nosniff"}});
  }catch{return error(503,"RELEASE_SOURCE_UNAVAILABLE","The release provider is temporarily unavailable.");}
 }
 if(path==="/api/v1/releases"||path==="/api/v1/releases/latest"||path==="/api/v1/downloads"||path==="/api/v1/changelog"||/^\/api\/v1\/releases\/[^/]+$/.test(path)){
 try{const releases=await allReleases(env,fetch,releasesHere);
 if(path==="/api/v1/releases/latest")return response({release:releases.find(r=>r.channel==="stable")||null});
 if(path==="/api/v1/downloads")return response({downloads:releases.flatMap(r=>r.assets.map(a=>({...a,version:r.version,channel:r.channel})))});
 if(path==="/api/v1/releases"||path==="/api/v1/changelog")return response({releases});
 const v=path.split("/").pop();if(!v||!semver.valid(v))return error(400,"INVALID_VERSION","Invalid semantic version.");
 const release=releases.find(r=>r.version===v);return release?response({release}):error(404,"NOT_FOUND","Release not found.");
 }catch{return error(503,"RELEASE_SOURCE_UNAVAILABLE","The release provider is temporarily unavailable.")}
 }
 return error(404,"NOT_FOUND","API endpoint not found.");
}
