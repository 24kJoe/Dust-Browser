import type {Environment} from "../db/client";
/**
 * Who can answer, in the order they are asked. Checked against each service's own pages on 29 December 2026.
 *  free:  costs nothing, within the service's limits.
 *  trial: a small credit that runs out.
 *  paid:  every answer costs money, so these are only asked with AI_ALLOW_PAID=1.
 * GitHub Models was retired on 30 July 2026, and a Qoder key runs coding agents instead of answering, so neither is here.
 */
export type Provider={
 id:string;name:string;plan:"free"|"trial"|"paid";key:string;url:string;models:string[];
 /** Letters of one question it can take on this plan. */
 letters:number;
 /** The service may read or learn from what free users send, so it never gets the text of a web page. */
 learns?:boolean;
 /** Its terms forbid the free plan for visitors from the EEA, the United Kingdom and Switzerland. */
 notInEurope?:boolean;
 extra?:Record<string,unknown>;
};
export const providers:Provider[]=[
 {id:"groq",name:"Groq",plan:"free",key:"GROQ_API_KEY",url:"https://api.groq.com/openai/v1",models:["openai/gpt-oss-120b","openai/gpt-oss-20b"],letters:16_000,extra:{reasoning_effort:"low"}},
 {id:"cloudflare",name:"Cloudflare",plan:"free",key:"CLOUDFLARE_API_TOKEN",url:"",models:["@cf/openai/gpt-oss-20b","@cf/zai-org/glm-4.7-flash"],letters:120_000},
 {id:"gemini",name:"Google Gemini",plan:"free",key:"GEMINI_API_KEY",url:"https://generativelanguage.googleapis.com/v1beta/openai",models:["gemini-helium","gemini-3.5-flash-lite"],letters:120_000,learns:true,notInEurope:true,extra:{reasoning_effort:"low"}},
 {id:"openrouter",name:"OpenRouter",plan:"free",key:"OPENROUTER_API_KEY",url:"https://openrouter.ai/api/v1",models:["google/gemma-4-31b-it:free","openrouter/free"],letters:120_000,learns:true},
 {id:"mistral",name:"Mistral",plan:"free",key:"MISTRAL_API_KEY",url:"https://api.mistral.ai/v1",models:["mistral-small-latest"],letters:120_000,learns:true},
 {id:"longcat",name:"LongCat",plan:"trial",key:"LONGCAT_API_KEY",url:"https://api.longcat.chat/openai/v1",models:["LongCat-2.6-Flash-Preview","LongCat-2.5"],letters:120_000,learns:true},
 {id:"bytez",name:"Bytez",plan:"trial",key:"BYTEZ_API_KEY",url:"https://api.bytez.com/models/v2/openai/v1",models:["Qwen/Qwen3-4B"],letters:24_000,learns:true},
 {id:"huggingface",name:"Hugging Face",plan:"trial",key:"HUGGINGFACE_API_KEY",url:"https://router.huggingface.co/v1",models:["openai/gpt-oss-20b"],letters:120_000},
 {id:"cerebras",name:"Cerebras",plan:"trial",key:"CEREBRAS_API_KEY",url:"https://api.cerebras.ai/v1",models:["gpt-oss-120b"],letters:80_000},
 {id:"deepseek",name:"DeepSeek",plan:"paid",key:"DEEPSEEK_API_KEY",url:"https://api.deepseek.com",models:["deepseek-flash"],letters:120_000,learns:true},
 {id:"grok",name:"Grok",plan:"paid",key:"GROK_API_KEY",url:"https://api.x.ai/v1",models:["grok-4.3"],letters:120_000},
 {id:"openai",name:"OpenAI",plan:"paid",key:"OPENAI_API_KEY",url:"https://api.openai.com/v1",models:["gpt-5.4-nano"],letters:120_000},
];
const text=(env:Environment,key:string)=>typeof env[key]==="string"?(env[key] as string).trim():"";
const https=(url:string)=>{try{const u=new URL(url);return u.protocol==="https:"&&!u.username?url.replace(/\/+$/,""):""}catch{return ""}};
export type Ready=Provider&{secret:string};
/** Those with a key. AI_MODELS_GROQ="a,b" and the like put other models in place of the ones above, without a new release. */
export function configured(env:Environment):Ready[]{
 return providers.flatMap(p=>{
  const secret=text(env,p.key),url=p.id==="cloudflare"?https(text(env,"CLOUDFLARE_BASE_URL")):p.url;
  // It becomes part of a header, so nothing in it may begin another one.
  if(!secret||!/^[\x21-\x7e]+$/.test(secret)||!url||p.plan==="paid"&&text(env,"AI_ALLOW_PAID")!=="1")return [];
  const own=text(env,"AI_MODELS_"+p.id.toUpperCase()).split(",").map(m=>m.trim()).filter(Boolean);
  return [{...p,url,secret,models:own.length?own:p.models}];
 });
}
const EUROPE=new Set("AT BE BG HR CY CZ DK EE FI FR DE GR HU IE IT LV LT LU MT NL PL PT RO SK SI ES SE IS LI NO CH GB".split(" "));
/** On Vercel the country comes from the host. When it is missing there, the stricter rule counts. */
export function inEurope(req:Request,env:Environment){const c=req.headers.get("x-vercel-ip-country");return env.VERCEL?!c||EUROPE.has(c):!!c&&EUROPE.has(c)}
