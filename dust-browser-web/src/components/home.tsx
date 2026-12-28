"use client";

import {useEffect,useState,type CSSProperties} from "react";
import Link from "./site-context";
import {ArrowUpRight,Check} from "lucide-react";
import {Ring,useSite} from "./site";
import {WindowsMark} from "./dust-preview";
import {articlePath} from "@/lib/article-url";
import {posts} from "@/lib/blog-content";
import {faq} from "@/lib/faq";
import {Accordion} from "./ui";

/** Pictures of the real program, one for each of these themes. The two colors are those of its frame. */
const looks=[
 {id:"dust",name:["Dust","Dust","Dust"],one:"#dfe5fa",two:"#f1dff2",dot:"#3e58c9"},
 {id:"aurora",name:["Northern lights","الشفق القطبي","Aurora"],one:"#c4e9e1",two:"#d5ddf5",dot:"#1c8f78"},
 {id:"dunes",name:["Dunes","كثبان","Dunas"],one:"#f3ddd0",two:"#f4e7cd",dot:"#c96f4a"},
 {id:"ocean",name:["Ocean","المحيط","Océano"],one:"#c9def4",two:"#c6e8ec",dot:"#2f78d8"},
 {id:"rose",name:["Rose","وردي","Rosa"],one:"#f5d5df",two:"#f3dfcf",dot:"#cc3f7c"},
 {id:"forest",name:["Forest","الغابة","Bosque"],one:"#cfe0d7",two:"#e2e8cf",dot:"#3f8060"},
] as const;

/** The way of the ring around the window: it goes behind it, and comes back in front. */
const way="M40 330A560 150 0 0 1 1160 330A560 150 0 0 1 40 330";
const specks=[[4,5],[9,3],[31,4],[37,7],[55,3],[58,5],[79,6],[84,3]];
function Orbit({front=false}:{front?:boolean}){
 return <svg className={"orbit"+(front?" front":"")} viewBox="0 0 1200 660" aria-hidden="true"><defs>{front&&<clipPath id="near"><rect x="-40" y="330" width="1280" height="320"/></clipPath>}</defs>
  <g transform="rotate(-11 600 330)"><g clipPath={front?"url(#near)":undefined}><ellipse cx="600" cy="330" rx="560" ry="150"/><ellipse className="thin" cx="600" cy="330" rx="536" ry="139"/>{specks.map(([at,r])=><circle key={at} r={r} style={{"--at":at+"%",offsetPath:`path("${way}")`} as CSSProperties}/>)}</g></g></svg>;
}

function Hero(){
 const {t,dark}=useSite();const [at,setAt]=useState(0),[known,setKnown]=useState<number[]>([0]);
 const look=looks[at],file=(id:string)=>"/shots/"+(id==="dust"&&dark?"dust-dark":id)+".webp";
 // The other pictures are fetched once the page is there, so that a click shows them at once.
 useEffect(()=>{const later=setTimeout(()=>setKnown(looks.map((_,i)=>i)),1800);return()=>clearTimeout(later)},[]);
 const choose=(i:number)=>{setKnown(k=>k.includes(i)?k:[...k,i]);setAt(i)};
 return <section className="hero" style={{"--dot":look.dot} as CSSProperties}>
  <div className="hero-words">
   <h1 data-arrive>{t("Your browser. Your space.","متصفحك. مساحتك.","Tu navegador. Tu espacio.")}</h1>
   <div className="hero-side" data-arrive><p>{t("Dust is a free Windows 11 browser that keeps work, study and home apart in one window, clears ads out of the way, and looks the way you like.","Dust متصفح مجاني لويندوز 11 يفصل بين العمل والدراسة والبيت في نافذة واحدة، ويبعد الإعلانات عن طريقك، ويظهر بالشكل الذي تحبه.","Dust es un navegador gratis para Windows 11 que separa trabajo, estudios y casa en una sola ventana, quita los anuncios de en medio y se ve como tú quieras.")}</p>
    <div className="hero-actions"><Link href="/download?start=1" className="product-download-button"><WindowsMark size={18}/>{t("Download for Windows","حمّل لويندوز","Descargar para Windows")}</Link><Link href="/whats-new" className="button secondary">{t("What's new","الجديد","Novedades")}</Link></div></div>
  </div>
  <div className="hero-stage"><Orbit/>
   <div className="hero-window" data-arrive>{looks.map((l,i)=>known.includes(i)&&<img key={l.id} src={file(l.id)} width={1264} height={851} data-on={i===at} aria-hidden={i!==at} alt={i===at?t("Dust with the theme "+l.name[0],"Dust بثيم "+l.name[1],"Dust con el tema "+l.name[2]):""} fetchPriority={i===0?"high":"low"}/>)}</div>
   <Orbit front/></div>
  <div className="hero-looks" role="group" aria-label={t("Themes","الثيمات","Temas")}>{looks.map((l,i)=><button key={l.id} type="button" aria-pressed={i===at} onClick={()=>choose(i)}><i style={{background:l.dot}}/>{t(l.name[0],l.name[1],l.name[2])}</button>)}</div>
 </section>;
}

function People(){
 const {t}=useSite();const [on,setOn]=useState(0);
 const people=[["#3e58c9",t("Personal","شخصي","Personal"),[t("Recipes","وصفات","Recetas"),t("Football","كرة القدم","Fútbol")]],["#b4552f",t("Work","عمل","Trabajo"),[t("Mail","البريد","Correo"),t("Meeting notes","ملاحظات الاجتماع","Notas de reunión"),t("Budget","الميزانية","Presupuesto")]],["#2f7d5b",t("Study","دراسة","Estudios"),[t("Biology","أحياء","Biología"),t("Library","المكتبة","Biblioteca")]]] as const;
 const [color,,tabs]=people[on];
 return <div className="art people" style={{"--c":color} as CSSProperties}>
  <div className="people-row" role="group" aria-label={t("Try the profiles","جرّب الملفات الشخصية","Prueba los perfiles")}>{people.map(([c,name],i)=><button key={c} type="button" aria-pressed={i===on} onClick={()=>setOn(i)} style={{"--c":c} as CSSProperties}><b>{name[0]}</b>{name}</button>)}</div>
  <div className="people-window" key={on}><div>{tabs.map((tab,i)=><span key={tab} data-first={i===0} style={{"--i":i} as CSSProperties}><i/>{tab}</span>)}</div><p aria-hidden="true"><i/><i/><i/></p></div>
 </div>;
}

function Bring(){
 const {t}=useSite();const [off,setOff]=useState<number[]>([]);
 const from=[["Chrome",t("Home","البيت","Casa")],["Chrome",t("Work","العمل","Trabajo")],["Firefox",t("Study","الدراسة","Estudios")]],count=from.length-off.length;
 return <div className="art bring" role="group" aria-label={t("Try the import","جرّب الاستيراد","Prueba la importación")}>{from.map(([browser,name],i)=>{const on=!off.includes(i);return <button key={i} type="button" role="switch" aria-checked={on} onClick={()=>setOff(o=>on?[...o,i]:o.filter(x=>x!==i))}><b>{browser[0]}</b><span>{browser}<small>{name}</small></span><i/></button>})}
  <p aria-live="polite"><Check size={18}/>{count===0?t("Nothing chosen","لم تختر شيئًا","Nada elegido"):count===1?t("One profile gets its own place in Dust","ملف واحد يأخذ مكانه في Dust","Un perfil tendrá su propio lugar en Dust"):count===2?t("Two profiles get their own place in Dust","ملفان يأخذ كل منهما مكانه في Dust","Dos perfiles tendrán su propio lugar en Dust"):t("Three profiles get their own place in Dust","ثلاثة ملفات يأخذ كل منها مكانه في Dust","Tres perfiles tendrán su propio lugar en Dust")}</p></div>;
}

export default function Home(){
 const {t}=useSite();
 const wall=(items:readonly (typeof looks)[number][])=>items.map(l=><img key={l.id} src={"/shots/"+l.id+".webp"} width={1264} height={851} loading="lazy" alt=""/>);
 const more=[
  [t("Fewer ads, fewer traps","إعلانات أقل وفخاخ أقل","Menos anuncios y trampas"),t("Ads, trackers and fake \u201cprove you are human\u201d pages are stopped on your computer. One click lets a site show everything.","الإعلانات والمتتبعات وصفحات «أثبت أنك إنسان» المزيفة تتوقف على جهازك. ونقرة واحدة تسمح لموقع بعرض كل شيء.","Los anuncios, rastreadores y falsas pruebas de «no soy un robot» se detienen en tu equipo. Un clic permite todo en un sitio."),"/privacy-protection"],
  [t("Time for one thing","وقت لشيء واحد","Tiempo para una sola cosa"),t("Focus mode closes the sites that pull you away, until the time is up.","وضع التركيز يغلق المواقع التي تشتتك حتى ينتهي الوقت.","El modo concentración cierra los sitios que te distraen hasta que acabe el tiempo."),"/help/article/focus-mode"],
  [t("Pages side by side","صفحات جنبًا إلى جنب","Páginas a la vez"),t("Up to four tabs share the window, each with its page alive.","حتى أربعة تبويبات تتقاسم النافذة، وكل صفحة تعمل.","Hasta cuatro pestañas comparten la ventana, todas activas."),"/productivity"],
  [t("Passwords behind your face or finger","كلمات المرور خلف وجهك أو بصمتك","Contraseñas tras tu cara o tu dedo"),t("They stay on this computer, sealed by Windows, and never reach our server.","تبقى على هذا الجهاز مؤمّنة بـWindows، ولا تصل إلى خادمنا أبدًا.","Se quedan en este equipo, selladas por Windows, y nunca llegan a nuestro servidor."),"/passwords-extensions"],
 ];
 return <div className="home">
  <Hero/>
  <section className="chapter" data-reveal><div className="chapter-words"><h2>{t("Three lives, one window","ثلاث حيوات في نافذة واحدة","Tres vidas, una ventana")}</h2><p>{t("Each profile has its own tabs, sign-ins and look. Switch with one click, or pull one out into its own window and drop it back.","لكل ملف شخصي تبويباته وحساباته وشكله. بدّل بنقرة، أو اسحب واحدًا إلى نافذة وحده ثم أعده إلى مكانه.","Cada perfil tiene sus pestañas, sesiones y aspecto. Cambia con un clic, o saca uno a su propia ventana y devuélvelo.")}</p><Link className="go" href="/help/article/manage-profiles">{t("About profiles","عن الملفات الشخصية","Sobre los perfiles")}<ArrowUpRight size={17}/></Link></div><People/></section>
  <section className="chapter mirrored" data-reveal><div className="chapter-words"><h2>{t("Your old browser comes along","متصفحك القديم يأتي معك","Tu navegador anterior viene contigo")}</h2><p>{t("Bookmarks, history and open tabs move over from every profile at once. Leave websites out, and take an import back with one button.","تنتقل الإشارات المرجعية والسجل وعلامات التبويب المفتوحة من كل الملفات دفعة واحدة. استثنِ ما تشاء من المواقع، وتراجع عن الاستيراد بزر واحد.","Marcadores, historial y pestañas abiertas llegan de todos los perfiles a la vez. Deja sitios fuera y deshaz una importación con un botón.")}</p><Link className="go" href="/whats-new">{t("What's new","الجديد","Novedades")}<ArrowUpRight size={17}/></Link></div><Bring/></section>
  <section className="wall"><div className="wall-words" data-reveal><h2>{t("Make it yours","اجعله لك","Hazlo tuyo")}</h2><p>{t("Twelve themes, your own pictures, and the shape of the window and tabs.","اثنا عشر ثيمًا، وصورك، وشكل النافذة والتبويبات.","Doce temas, tus imágenes y la forma de la ventana y las pestañas.")}</p><Link className="go" href="/personalization">{t("About appearance","عن المظهر","Sobre el aspecto")}<ArrowUpRight size={17}/></Link></div>
   <div className="wall-rows" aria-hidden="true"><div>{wall([looks[1],looks[2],looks[3]])}</div><div>{wall([looks[4],looks[5],looks[0]])}</div></div></section>
  <section className="lines" aria-label={t("What Dust does","ماذا يفعل Dust","Qué hace Dust")}>{more.map(([title,text,href])=><Link key={href} href={href} data-reveal><h2>{title}</h2><p>{text}</p><ArrowUpRight size={26}/></Link>)}</section>
  <section className="home-pair" data-reveal><div className="home-news-head"><h2>{t("Good to know","معلومات تهمّك","Conviene saberlo")}</h2><Link className="go" href="/faq">{t("All questions","كل الأسئلة","Todas las preguntas")}<ArrowUpRight size={17}/></Link></div>
   <Accordion items={faq.slice(0,6).map(q=>({id:q.id,title:t(...q.question),body:<p>{t(...q.answer)}</p>}))}/></section>
  <section className="home-pair" data-reveal><div className="home-news-head"><h2>{t("From the blog","من المدونة","Del blog")}</h2><Link className="go" href="/blog">{t("All articles","كل المقالات","Todos los artículos")}<ArrowUpRight size={17}/></Link></div>
   <div className="home-posts">{posts.slice(0,3).map(p=><Link key={p.id} href={articlePath(p.id)}><h3>{t(p.title[0],p.title[1],p.title[2])}</h3><p>{t(p.description[0],p.description[1],p.description[2])}</p></Link>)}</div></section>
  <section className="home-end"><Ring/><h2 data-reveal>{t("Try it today","جرّبه اليوم","Pruébalo hoy")}</h2><p>{t("6 MB, free, and no account needed.","6 ميجابايت، مجاني، ومن دون حساب.","6 MB, gratis y sin cuenta.")}</p><Link href="/download?start=1" className="product-download-button"><WindowsMark size={18}/>{t("Download for Windows","حمّل لويندوز","Descargar para Windows")}</Link></section>
 </div>;
}
