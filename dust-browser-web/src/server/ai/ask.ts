import type {Ready} from "./providers";
export type Message={role:"system"|"user"|"assistant";content:string};
export type Why="key"|"credit"|"limit"|"model"|"busy"|"empty";
/** How a service that can't answer now is left alone, in seconds. */
export const rest:Record<Why,number>={key:6*3600,credit:6*3600,limit:300,model:3600,busy:60,empty:60};
export class NoAnswer extends Error{constructor(readonly why:Why,readonly seconds=rest[why]){super(why)}}
function whyOf(status:number):Why{return status===401||status===403?"key":status===402?"credit":status===429?"limit":status===400||status===404||status===410||status===422?"model":"busy"}
function wait(header:string|null){const n=Number(header);return header&&Number.isFinite(n)&&n>0?Math.min(Math.max(n,30),86_400):undefined}
/** Some models write down what they think first. That part is not the answer. */
export function withoutThoughts(){
 let held="",state:"start"|"thinking"|"answer"="start";
 return (part:string)=>{
  if(state==="answer")return part;
  held+=part;
  if(state==="start"){
   const begin=held.trimStart();
   if(begin.length<7&&"<think>".startsWith(begin))return "";
   if(!begin.startsWith("<think>")){state="answer";const all=held;held="";return all}
   state="thinking";
  }
  const end=held.indexOf("</think>");
  if(end<0)return "";
  state="answer";const rest=held.slice(end+8).trimStart();held="";return rest;
 };
}
/** Asks one model. Returns after its first word, so that another one can still be asked when none comes. */
export async function ask(p:Ready,model:string,messages:Message[],signal:AbortSignal,fetcher:typeof fetch=fetch,patience=15_000){
 const stop=new AbortController(),abort=()=>stop.abort();
 if(signal.aborted)abort();else signal.addEventListener("abort",abort,{once:true});
 let clock=setTimeout(abort,patience);
 const more=()=>{clearTimeout(clock);clock=setTimeout(abort,patience)},done=()=>{clearTimeout(clock);signal.removeEventListener("abort",abort)};
 try{
  const r=await fetcher(p.url+"/chat/completions",{method:"POST",redirect:"error",signal:stop.signal,headers:{"Content-Type":"application/json",Accept:"text/event-stream",Authorization:"Bearer "+p.secret},body:JSON.stringify({model,messages,stream:true,max_tokens:4000,...p.extra})});
  if(!r.ok||!r.body){await r.body?.cancel().catch(()=>{});const why=whyOf(r.status);throw new NoAnswer(why,why==="limit"?wait(r.headers.get("retry-after")):undefined)}
  const reader=r.body.getReader(),decoder=new TextDecoder(),clean=withoutThoughts();let rest="",long=false,over=false;
  const next=async():Promise<string|null>=>{
   while(!over){
    const {value,done:end}=await reader.read();more();
    rest+=end?decoder.decode()+"\n":decoder.decode(value,{stream:true});
    const lines=rest.split("\n");rest=lines.pop()!;let words="";
    for(const line of lines){
     if(!line.startsWith("data:"))continue;const data=line.slice(5).trim();
     if(data==="[DONE]"){over=true;break}
     let said;try{said=JSON.parse(data)}catch{continue}
     if(said.error)throw new NoAnswer("busy");
     const c=said.choices?.[0];if(c?.finish_reason==="length")long=true;
     if(typeof c?.delta?.content==="string")words+=clean(c.delta.content);
    }
    if(end)over=true;
    if(words)return words;
   }
   return null;
  };
  const first=await next();if(!first?.trim()&&over)throw new NoAnswer("empty");
  return {first:first??"",
   /** The rest of the answer, bit by bit. */
   async *rest(){try{let words;while((words=await next())!==null)yield words}finally{done();await reader.cancel().catch(()=>{})}},
   get long(){return long}};
 }catch(e){done();throw e instanceof NoAnswer?e:new NoAnswer("busy")}
}
