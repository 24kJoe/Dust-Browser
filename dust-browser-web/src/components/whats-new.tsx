"use client";
import {useEffect,useRef,useState,useSyncExternalStore,type CSSProperties,type ReactNode} from "react";
import Link from "./site-context";
import {ArrowDownToLine,BadgeCheck,Check,FileDown,Fingerprint,Globe2,Home,MousePointer2,Search,Sparkles} from "lucide-react";
import {useSite} from "./site";
import {EditorialReleaseNotes} from "./cms-public";
import {DustType} from "./dust-type";
import {stories,storyOf,type Scene} from "@/lib/whats-new";

/** Dust opens this page with ?version= after an update. */
const none=()=>()=>{};
function useQuestion(name:string){return useSyncExternalStore(none,()=>{const v=new URLSearchParams(location.search).get(name);return v&&/^\d+\.\d+\.\d+(-[\w.]+)?$/.test(v)?v:null},()=>null)}
/** True once the node was seen, so that a scene starts when somebody looks at it. */
function useSeen<T extends Element>(){
 const ref=useRef<T>(null),[seen,setSeen]=useState(false);
 useEffect(()=>{const node=ref.current;if(!node)return;const look=new IntersectionObserver(([e])=>{if(e.isIntersecting){setSeen(true);look.disconnect()}},{threshold:.35});look.observe(node);return()=>look.disconnect()},[]);
 return [ref,seen] as const;
}

const themes=[
 {id:"dust",name:["Dust","Dust","Dust"],one:"#dfe5fa",two:"#f1dff2",sheet:"radial-gradient(60% 80% at 10% 0,#cfd8fb,transparent),radial-gradient(60% 80% at 95% 5%,#f0d6f0,transparent),#fff",ink:"#171a21",dot:"#3e58c9",round:12},
 {id:"ocean",name:["Ocean","المحيط","Océano"],one:"#c8dcf6",two:"#c3e6ea",sheet:"center/cover url(/scenes/silk.webp)",ink:"#fff",dot:"#2f78d8",round:14},
 {id:"dunes",name:["Dunes","كثبان","Dunas"],one:"#f1d9cf",two:"#f5e6cb",sheet:"center/cover url(/scenes/dunes.webp)",ink:"#fff",dot:"#c96f4a",round:12},
 {id:"forest",name:["Forest","الغابة","Bosque"],one:"#cfe0d7",two:"#dfe6cb",sheet:"center/cover url(/scenes/mist.webp)",ink:"#fff",dot:"#3f8060",round:12},
 {id:"mint",name:["Mint","نعناع","Menta"],one:"#c5e8e0",two:"#cfe5f4",sheet:"radial-gradient(70% 90% at 10% 0,#c4ebe2,transparent),#fff",ink:"#13251f",dot:"#1f9a84",round:18},
 {id:"paper",name:["Paper","ورق","Papel"],one:"#e9e2d1",two:"#ece7dc",sheet:"#fdfcf9",ink:"#2b2618",dot:"#a08a5c",round:4},
] as const;
type Theme=(typeof themes)[number];

function MiniWindow({theme,frame="float",tabs="pill",children}:{theme:Theme;frame?:"float"|"full";tabs?:"pill"|"joined"|"line";children?:ReactNode}){
 const {t}=useSite();
 return <div className="news-window" data-frame={frame} data-tabs={tabs} style={{"--one":theme.one,"--two":theme.two,"--sheet":theme.sheet,"--sheet-ink":theme.ink,"--dot":theme.dot,"--round":theme.round+"px"} as CSSProperties} aria-hidden="true">
  <div className="news-strip"><span className="news-tab on"><Home size={12}/>{t("New tab","تبويب جديد","Pestaña nueva")}</span><span className="news-tab"><Globe2 size={12}/>{t("Reading","قراءة","Lectura")}</span><i/><i/><i/></div>
  <div className="news-bar"><span className="news-address"><Search size={12}/>{t("Search or enter website name","ابحث أو اكتب اسم موقع","Busca o escribe un sitio")}</span><b/></div>
  <div className="news-page"><span key={theme.id} className="news-backdrop"/>{children??<><strong>{t("Good morning","صباح الخير","Buenos días")}</strong><span className="news-search"><Search size={13}/></span></>}</div>
 </div>;
}
function ThemesScene(){
 const {t}=useSite();const [at,setAt]=useState(0),touched=useRef(false);const [ref,seen]=useSeen<HTMLDivElement>();
 useEffect(()=>{
  if(!seen||window.matchMedia("(prefers-reduced-motion: reduce)").matches)return;
  const clock=setInterval(()=>{if(!touched.current&&!document.hidden)setAt(n=>(n+1)%themes.length)},2600);return()=>clearInterval(clock);
 },[seen]);
 return <div ref={ref} className="news-scene"><MiniWindow theme={themes[at]}/><div className="news-choices" role="group" aria-label={t("Themes","الثيمات","Temas")}>{themes.map((x,i)=><button key={x.id} type="button" aria-pressed={i===at} onClick={()=>{touched.current=true;setAt(i)}}><i style={{background:`linear-gradient(135deg,${x.dot},${x.two})`}}/>{t(x.name[0],x.name[1],x.name[2])}</button>)}</div></div>;
}
function FrameScene(){
 const {t}=useSite();const [frame,setFrame]=useState<"float"|"full">("float"),[tabs,setTabs]=useState<"pill"|"joined"|"line">("pill");
 return <div className="news-scene"><MiniWindow theme={themes[0]} frame={frame} tabs={tabs}/><div className="news-choices">
  <span role="group" aria-label={t("Shape of the window","شكل النافذة","Forma de la ventana")}>{([["float","Floating page","صفحة عائمة","Página flotante"],["full","Edge to edge","من الحافة إلى الحافة","De borde a borde"]] as const).map(([id,en,ar,es])=><button type="button" key={id} aria-pressed={frame===id} onClick={()=>setFrame(id)}>{t(en,ar,es)}</button>)}</span>
  <span role="group" aria-label={t("Shape of the tabs","شكل علامات التبويب","Forma de las pestañas")}>{([["pill","Floating tabs","تبويبات عائمة","Pestañas flotantes"],["joined","Joined","متصلة","Unidas"],["line","Line","خط","Línea"]] as const).map(([id,en,ar,es])=><button type="button" key={id} aria-pressed={tabs===id} onClick={()=>setTabs(id)}>{t(en,ar,es)}</button>)}</span></div></div>;
}
const places=["dust://settings/privacy","dust://history","dust://downloads","dust://passwords"];
function AddressScene(){
 const [ref,seen]=useSeen<HTMLDivElement>();const [state,setState]=useState({at:0,length:places[0].length});
 useEffect(()=>{
  if(!seen||window.matchMedia("(prefers-reduced-motion: reduce)").matches)return;
  let timer=0,at=0,length=7;
  function step(){
   const word=places[at];
   if(length<word.length){length++;timer=window.setTimeout(step,62)}else{timer=window.setTimeout(()=>{at=(at+1)%places.length;length=7;step()},1700)}
   setState({at,length});
  }
  step();return()=>clearTimeout(timer);
 },[seen]);
 const done=state.length===places[state.at].length;
 return <div ref={ref} className="news-scene news-type" aria-hidden="true"><div className="news-typed" dir="ltr"><span className="news-chip"><b/>Dust</span><span>{places[state.at].slice(0,state.length)}</span><i/></div>
  <div className={"news-result"+(done?" shown":"")}><span className="news-side">{[0,1,2,3,4].map(i=><i key={i} className={i===state.at?"on":""}/>)}</span><span className="news-lines">{[0,1,2,3].map(i=><i key={i} style={{"--i":i} as CSSProperties}><b/></i>)}</span></div></div>;
}
function ProfilesScene(){
 const {t}=useSite();const [ref,seen]=useSeen<HTMLDivElement>();
 const people=[["M","#17766f",t("Me","أنا","Yo")],["W","#3e58c9",t("Work","العمل","Trabajo")],["S","#bf3f7f",t("Study","الدراسة","Estudios")]];
 return <div ref={ref} className={"news-scene news-people"+(seen?" go":"")} aria-hidden="true">{people.map(([letter,color,name],i)=><div key={letter} className={"news-person"+(i===1?" picked":"")} style={{"--c":color,"--i":i} as CSSProperties}><span>{letter}<svg viewBox="0 0 80 80"><circle cx="40" cy="40" r="37" pathLength="1"/></svg></span><b>{name}</b><small><Check size={12}/>{t("Ready","جاهز","Listo")}</small></div>)}<MousePointer2 className="news-pointer" size={26}/></div>;
}
function UpdatesScene(){
 const {t}=useSite();const [ref,seen]=useSeen<HTMLDivElement>();
 const steps=[[FileDown,t("Loaded from this website","يُحمّل من هذا الموقع","Se descarga de este sitio")],[Fingerprint,t("Signature checked","يُتحقق من التوقيع","Se comprueba la firma")],[BadgeCheck,t("Starts, then takes its place","يعمل، ثم يأخذ مكانه","Arranca y ocupa su lugar")]] as const;
 return <div ref={ref} className={"news-scene news-steps"+(seen?" go":"")}><ol>{steps.map(([Icon,label],i)=><li key={label} style={{"--i":i} as CSSProperties}><span><Icon size={24}/></span>{label}</li>)}</ol></div>;
}
const scenes:Record<Scene,()=>ReactNode>={themes:ThemesScene,frame:FrameScene,address:AddressScene,profiles:ProfilesScene,updates:UpdatesScene};

export function WhatsNew(){
 const {t}=useSite();const running=useQuestion("version"),before=useQuestion("from");
 const story=storyOf(running),updated=running===story.version;
 return <div className="news">
  <section className="news-hero">
   <span className="news-pill" data-arrive>{updated?<><Check size={16}/>{before?t(`Updated from ${before}`,`تم التحديث من ${before}`,`Actualizado desde ${before}`):t("You have this version","لديك هذا الإصدار","Tienes esta versión")}</>:<><Sparkles size={16}/>{t("New version","إصدار جديد","Versión nueva")}</>}</span>
   <h1 data-arrive>{t("What's new in Dust","الجديد في Dust","Novedades de Dust")} <bdi className="news-number">{story.version}</bdi></h1>
   <DustType text={story.version.replace(/\.0$/,"")}/>
   <p data-arrive>{t(...story.lead)}</p>
   <div className="modern-hero-actions" data-arrive>{updated?<a href="#news-first" className="button primary">{t("See what changed","شاهد ما تغيّر","Ver los cambios")}</a>:<Link href="/download?start=1" className="product-download-button"><ArrowDownToLine size={18}/>{t("Download for Windows","حمّل لويندوز","Descargar para Windows")}</Link>}<Link href="/releases" className="button secondary modern-secondary">{t("All versions","كل الإصدارات","Todas las versiones")}</Link></div>
  </section>
  <div id="news-first">{story.parts.map((part,i)=>{const View=scenes[part.scene];return <section key={part.scene} className={"news-part"+(i%2?" swap":"")} data-reveal><div className="news-words"><h2>{t(...part.title)}</h2><p>{t(...part.text)}</p></div><View/></section>})}</div>
  {story.more.length>0&&<section className="news-more" data-reveal><h2>{t("And also","وأيضًا","Y además")}</h2><ul>{story.more.map(w=><li key={w[0]}><Check size={18}/>{t(...w)}</li>)}</ul></section>}
  {stories.length>1&&<section className="news-older" data-reveal><h2>{t("Earlier versions","إصدارات سابقة","Versiones anteriores")}</h2>{stories.filter(s=>s!==story).map(s=><p key={s.version}><bdi>{s.version}</bdi> {t(...s.lead)}</p>)}</section>}
  <EditorialReleaseNotes/>
  <section className="news-end" data-reveal><h2>{updated?t("Something not right?","هناك ما لا يعمل؟","¿Algo no va bien?"):t("Ready to try it?","جاهز للتجربة؟","¿Listo para probarlo?")}</h2><p>{updated?t("Tell us what happened. Dust can also go back to the version before, under Settings, Updates.","أخبرنا بما حدث. يستطيع Dust أيضًا الرجوع إلى الإصدار السابق من الإعدادات ثم التحديثات.","Cuéntanos qué pasó. Dust también puede volver a la versión anterior en Ajustes, Actualizaciones."):t("For Windows 11. Once it is installed, Dust keeps itself up to date.","لويندوز 11. بعد تثبيته يحدّث Dust نفسه.","Para Windows 11. Una vez instalado, Dust se actualiza solo.")}</p>{updated?<Link className="button primary" href="/help/report">{t("Report a problem","أبلغ عن مشكلة","Informar de un problema")}</Link>:<Link href="/download?start=1" className="product-download-button"><ArrowDownToLine size={18}/>{t("Get Dust","حمّل Dust","Obtener Dust")}</Link>}</section>
 </div>;
}
