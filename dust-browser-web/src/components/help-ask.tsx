"use client";
import {useEffect,useRef,useState} from "react";
import {ArrowUp,ArrowUpRight,MessageCircleQuestion,X} from "lucide-react";
import Link,{useSite} from "./site-context";
import {Button,Textarea} from "./ui";
import {readAnswer} from "@/lib/answer";
import {getArticle} from "@/lib/help-content";
type Line={role:"user"|"assistant";content:string;articles?:string[];failed?:boolean};
/** Answers from the help articles, beside every page of the help center. What is asked stays in this page only. */
export function HelpAsk(){
 const {t,lang}=useSite(),[open,setOpen]=useState(false),[talk,setTalk]=useState<Line[]>([]),[text,setText]=useState(""),[busy,setBusy]=useState(false);
 const box=useRef<HTMLTextAreaElement>(null),button=useRef<HTMLButtonElement>(null),list=useRef<HTMLDivElement>(null),stop=useRef<AbortController|null>(null);
 useEffect(()=>()=>stop.current?.abort(),[]);
 useEffect(()=>{if(open)box.current?.focus()},[open]);
 useEffect(()=>{list.current?.scrollTo({top:list.current.scrollHeight})},[talk]);
 const close=()=>{setOpen(false);button.current?.focus()};
 async function send(question:string){
  question=question.trim();if(!question||busy)return;
  const asked:Line[]=[...talk,{role:"user",content:question}],show=(line:Partial<Line>)=>setTalk([...asked,{role:"assistant",content:"",...line}]);
  show({});setText("");setBusy(true);const mine=stop.current=new AbortController();
  const nobody=(articles:string[])=>show({failed:true,articles,content:articles.length?t("I can't answer right now, but these articles should help.","لا أستطيع الإجابة الآن، لكن هذه المقالات قد تفيدك.","Ahora no puedo responder, pero estos artículos pueden ayudarte."):t("I found nothing about this. Write to us and we'll look at it.","لم أجد شيئًا عن هذا. راسلنا وسننظر فيه.","No encontré nada sobre esto. Escríbenos y lo miraremos.")});
  try{
   const history=asked.filter(l=>!l.failed).slice(-7).map(({role,content})=>({role,content:content.slice(0,3000)}));
   const r=await fetch("/api/v1/ai/help",{method:"POST",credentials:"omit",headers:{"Content-Type":"application/json"},body:JSON.stringify({lang,messages:history}),signal:mine.signal});
   if(!r.ok||!r.body||r.headers.get("content-type")?.startsWith("application/json")){nobody((await r.json().catch(()=>null))?.articles??[]);return}
   let got="",articles:string[]=[],end="";
   for await(const part of readAnswer(r.body)){if(part.articles)articles=part.articles;if(part.text)got+=part.text;if(part.end)end=part.end;show({content:got,articles:end?articles:undefined})}
   if(!got.trim())nobody(articles);
  }catch{if(!mine.signal.aborted)nobody([])}
  finally{setBusy(false);box.current?.focus()}
 }
 const starts=[t("How do I bring my bookmarks?","كيف أنقل إشاراتي المرجعية؟","¿Cómo traigo mis marcadores?"),t("How do I update Dust?","كيف أحدّث Dust؟","¿Cómo actualizo Dust?"),t("A website doesn't work","موقع لا يعمل","Un sitio no funciona")];
 return <div className="hc-ask" data-open={open}>
  {open&&<section role="dialog" aria-label={t("Ask a question","اسأل سؤالًا","Haz una pregunta")} onKeyDown={e=>{if(e.key==="Escape"){e.stopPropagation();close()}}}>
   <header><div><h2>{t("How can we help?","كيف نساعدك؟","¿Cómo podemos ayudarte?")}</h2><small>{t("Automatic answers from our help articles","إجابات آلية من مقالات المساعدة","Respuestas automáticas de nuestros artículos")}</small></div><Button variant="icon" aria-label={t("Close","إغلاق","Cerrar")} onClick={close}><X size={18}/></Button></header>
   <div className="hc-ask-talk" ref={list} role="log" aria-live="polite" aria-busy={busy}>
    {talk.length===0?<ul>{starts.map(s=><li key={s}><button type="button" onClick={()=>void send(s)}>{s}</button></li>)}</ul>
    :talk.map((l,i)=><div key={i} className={"hc-ask-"+l.role} dir="auto">{l.content?<p>{l.content}</p>:<span className="hc-ask-wait" role="status" aria-label={t("Looking…","جاري البحث…","Buscando…")}><i/><i/><i/></span>}{l.articles?.map(getArticle).map(a=>a&&<Link key={a.id} href={"/help/article/"+a.id}>{t(...a.title)}<ArrowUpRight size={15} aria-hidden="true"/></Link>)}{l.failed&&<Link href="/help/report">{t("Write to us","راسلنا","Escríbenos")}<ArrowUpRight size={15} aria-hidden="true"/></Link>}</div>)}
   </div>
   <form onSubmit={e=>{e.preventDefault();void send(text)}}><Textarea ref={box} rows={1} dir="auto" value={text} maxLength={600} placeholder={t("Write your question","اكتب سؤالك","Escribe tu pregunta")} aria-label={t("Your question","سؤالك","Tu pregunta")} onChange={e=>setText(e.target.value)} onKeyDown={e=>{if(e.key==="Enter"&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();void send(text)}}}/><Button type="submit" aria-label={t("Send","إرسال","Enviar")} disabled={busy||!text.trim()}><ArrowUp size={19}/></Button></form>
   <p>{t("Leave out passwords and private details.","لا تكتب كلمات مرور أو بيانات خاصة.","No escribas contraseñas ni datos privados.")} <Link href="/privacy">{t("Privacy","الخصوصية","Privacidad")}</Link></p>
  </section>}
  <button ref={button} type="button" className="hc-ask-open" aria-expanded={open} onClick={()=>open?close():setOpen(true)}><MessageCircleQuestion size={21} aria-hidden="true"/><span>{t("Ask a question","اسأل سؤالًا","Haz una pregunta")}</span></button>
 </div>;
}
