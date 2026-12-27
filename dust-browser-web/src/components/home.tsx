"use client";

import {useEffect,useState,type CSSProperties} from "react";
import Link from "./site-context";
import {ArrowDownToLine,ArrowUpRight,BadgeCheck,Columns2,Fingerprint,Languages,PackageCheck,Play,ShieldCheck,Timer,UserRoundX} from "lucide-react";
import {useSite} from "./site";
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

function Hero(){
 const {t,dark}=useSite();const [at,setAt]=useState(0),[known,setKnown]=useState<number[]>([0]);
 const look=looks[at],file=(id:string)=>"/shots/"+(id==="dust"&&dark?"dust-dark":id)+".webp";
 // The other pictures are fetched once the page is there, so that a click shows them at once.
 useEffect(()=>{const later=setTimeout(()=>setKnown(looks.map((_,i)=>i)),1800);return()=>clearTimeout(later)},[]);
 const choose=(i:number)=>{setKnown(k=>k.includes(i)?k:[...k,i]);setAt(i)};
 return <section className="hero" style={{"--one":look.one,"--two":look.two,"--dot":look.dot} as CSSProperties}>
  <div className="hero-words">
   <h1 data-arrive>{t("Your browser. Your space.","متصفحك. مساحتك.","Tu navegador. Tu espacio.")}</h1>
   <p data-arrive>{t("Dust is a free Windows 11 browser that keeps work, study and home apart in one window, clears ads out of the way, and looks the way you like.","Dust متصفح مجاني لويندوز 11 يفصل بين العمل والدراسة والبيت في نافذة واحدة، ويبعد الإعلانات عن طريقك، ويظهر بالشكل الذي تحبه.","Dust es un navegador gratis para Windows 11 que separa trabajo, estudios y casa en una sola ventana, quita los anuncios de en medio y se ve como tú quieras.")}</p>
   <div className="hero-actions" data-arrive><Link href="/download?start=1" className="product-download-button"><WindowsMark size={18}/>{t("Download for Windows","حمّل لويندوز","Descargar para Windows")}</Link><Link href="/whats-new" className="button secondary">{t("What's new","الجديد","Novedades")}</Link></div>
   <small data-arrive>{t("Free. For Windows 11. No account needed.","مجاني. لويندوز 11. من دون حساب.","Gratis. Para Windows 11. Sin cuenta.")}</small>
  </div>
  <div className="hero-window" data-arrive>{looks.map((l,i)=>known.includes(i)&&<img key={l.id} src={file(l.id)} width={1264} height={851} data-on={i===at} aria-hidden={i!==at} alt={i===at?t("Dust with the theme "+l.name[0],"Dust بثيم "+l.name[1],"Dust con el tema "+l.name[2]):""} fetchPriority={i===0?"high":"low"}/>)}</div>
  <div className="hero-looks" role="group" aria-label={t("Themes","الثيمات","Temas")}>{looks.map((l,i)=><button key={l.id} type="button" aria-pressed={i===at} onClick={()=>choose(i)}><i style={{background:`linear-gradient(135deg,${l.dot},${l.two})`}}/>{t(l.name[0],l.name[1],l.name[2])}</button>)}</div>
 </section>;
}

function PeopleArt(){
 const {t}=useSite();const [on,setOn]=useState(0);
 const people=[["#3e58c9","#dfe5fa",t("Personal","شخصي","Personal"),[t("Recipes","وصفات","Recetas"),t("Football","كرة القدم","Fútbol")]],["#b4552f","#f6e0d3",t("Work","عمل","Trabajo"),[t("Mail","البريد","Correo"),t("Meeting notes","ملاحظات الاجتماع","Notas de reunión"),t("Budget","الميزانية","Presupuesto")]],["#2f7d5b","#d5e9df",t("Study","دراسة","Estudios"),[t("Biology","أحياء","Biología"),t("Library","المكتبة","Biblioteca")]]] as const;
 const [color,soft,,tabs]=people[on];
 return <div className="art-people" style={{"--c":color,"--s":soft} as CSSProperties}>
  <div className="art-row" role="group" aria-label={t("Try the profiles","جرّب الملفات الشخصية","Prueba los perfiles")}>{people.map(([c,,name],i)=><button key={c} type="button" aria-pressed={i===on} onClick={()=>setOn(i)} style={{"--c":c} as CSSProperties}><b>{name[0]}</b>{name}</button>)}</div>
  <div className="art-tabs" key={on}>{tabs.map((tab,i)=><span key={tab} style={{"--i":i} as CSSProperties}><i/>{tab}</span>)}</div>
 </div>;
}

export default function Home(){
 const {t,dark}=useSite();
 return <div className="dust-home home">
  <Hero/>
  <section className="home-grid" aria-label={t("What Dust does","ماذا يفعل Dust","Qué hace Dust")}>
   <article className="tile wide" data-reveal><div className="tile-words"><h2>{t("Three lives, one window","ثلاث حيوات في نافذة واحدة","Tres vidas, una ventana")}</h2><p>{t("Each profile has its own tabs, sign-ins and look. Switch with one click, or pull one out into its own window and drop it back.","لكل ملف شخصي تبويباته وحساباته وشكله. بدّل بنقرة، أو اسحب واحدًا إلى نافذة وحده ثم أعده إلى مكانه.","Cada perfil tiene sus pestañas, sesiones y aspecto. Cambia con un clic, o saca uno a su propia ventana y devuélvelo.")}</p><Link href="/help/article/manage-profiles">{t("About profiles","عن الملفات الشخصية","Sobre los perfiles")}<ArrowUpRight size={16}/></Link></div><PeopleArt/></article>
   <article className="tile focus" data-reveal><div className="art-focus" aria-hidden="true"><svg viewBox="0 0 120 120"><circle cx="60" cy="60" r="52"/><circle cx="60" cy="60" r="52" pathLength={100}/></svg><strong>25:00</strong></div><div className="tile-words"><h2>{t("Time for one thing","وقت لشيء واحد","Tiempo para una sola cosa")}</h2><p>{t("Focus mode closes the sites that pull you away, until the time is up.","وضع التركيز يغلق المواقع التي تشتتك حتى ينتهي الوقت.","El modo concentración cierra los sitios que te distraen hasta que acabe el tiempo.")}</p><Link href="/help/article/focus-mode">{t("About focus","عن التركيز","Sobre la concentración")}<ArrowUpRight size={16}/></Link></div></article>
   <article className="tile shield" data-reveal><div className="tile-words"><span className="tile-mark"><ShieldCheck size={24}/></span><h2>{t("Fewer ads, fewer traps","إعلانات أقل وفخاخ أقل","Menos anuncios y trampas")}</h2><p>{t("Ads, trackers and fake \u201cprove you are human\u201d pages are stopped on your computer. One click lets a site show everything.","الإعلانات والمتتبعات وصفحات «أثبت أنك إنسان» المزيفة تتوقف على جهازك. ونقرة واحدة تسمح لموقع بعرض كل شيء.","Los anuncios, rastreadores y falsas pruebas de «no soy un robot» se detienen en tu equipo. Un clic permite todo en un sitio.")}</p></div></article>
   <article className="tile" data-reveal><div className="tile-words"><span className="tile-mark"><Columns2 size={24}/></span><h2>{t("Two pages side by side","صفحتان جنبًا إلى جنب","Dos páginas a la vez")}</h2><p>{t("Up to four tabs share the window, each with its page alive.","حتى أربعة تبويبات تتقاسم النافذة، وكل صفحة تعمل.","Hasta cuatro pestañas comparten la ventana, todas activas.")}</p></div><div className="art-split" aria-hidden="true"><i/><i/></div></article>
   <article className="tile" data-reveal><div className="tile-words"><span className="tile-mark"><Fingerprint size={24}/></span><h2>{t("Passwords behind your face or finger","كلمات المرور خلف وجهك أو بصمتك","Contraseñas tras tu cara o tu dedo")}</h2><p>{t("They stay on this computer, sealed by Windows, and never reach our server.","تبقى على هذا الجهاز مؤمّنة بـWindows، ولا تصل إلى خادمنا أبدًا.","Se quedan en este equipo, selladas por Windows, y nunca llegan a nuestro servidor.")}</p></div></article>
   <article className="tile looks" data-reveal><div className="tile-words"><h2>{t("Make it yours","اجعله لك","Hazlo tuyo")}</h2><p>{t("Twelve themes, your own pictures, and the shape of the window and tabs.","اثنا عشر ثيمًا، وصورك، وشكل النافذة والتبويبات.","Doce temas, tus imágenes y la forma de la ventana y las pestañas.")}</p><Link href="/personalization">{t("About appearance","عن المظهر","Sobre el aspecto")}<ArrowUpRight size={16}/></Link></div><img src={dark?"/shots/settings-dark.webp":"/shots/settings.webp"} width={1264} height={851} loading="lazy" alt={t("The appearance settings of Dust","إعدادات المظهر في Dust","Los ajustes de aspecto de Dust")}/></article>
  </section>
  <section className="home-facts" data-reveal>{([[ArrowDownToLine,t("6 MB to download","6 ميجابايت للتحميل","6 MB de descarga")],[BadgeCheck,t("Every update is signed","كل تحديث موقّع","Cada actualización va firmada")],[UserRoundX,t("No account needed","لا تحتاج إلى حساب","Sin necesidad de cuenta")],[Languages,t("English, Arabic and Spanish","العربية والإنجليزية والإسبانية","Español, inglés y árabe")]] as const).map(([Icon,text])=><span key={text}><Icon size={20}/>{text}</span>)}</section>
  <section className="home-news" data-reveal><div className="home-news-head"><h2>{t("From the blog","من المدونة","Del blog")}</h2><Link href="/blog">{t("All articles","كل المقالات","Todos los artículos")}<ArrowUpRight size={16}/></Link></div>
   <div className="home-news-list">{posts.slice(0,3).map((p,i)=>{const Icon=[PackageCheck,Play,ShieldCheck][i]??Timer;return <Link key={p.id} href={articlePath(p.id)}><span className="tile-mark"><Icon size={22}/></span><h3>{t(p.title[0],p.title[1],p.title[2])}</h3><p>{t(p.description[0],p.description[1],p.description[2])}</p></Link>})}</div></section>
  <section className="home-faq" data-reveal><div className="home-news-head"><h2>{t("Good to know","معلومات تهمّك","Conviene saberlo")}</h2><Link href="/faq">{t("All questions","كل الأسئلة","Todas las preguntas")}<ArrowUpRight size={16}/></Link></div>
   <Accordion items={faq.slice(0,6).map(q=>({id:q.id,title:t(...q.question),body:<p>{t(...q.answer)}</p>}))}/></section>
  <section className="home-end" data-reveal><h2>{t("Try it today","جرّبه اليوم","Pruébalo hoy")}</h2><p>{t("Bring your bookmarks, pick a theme, and see how it feels.","انقل إشاراتك المرجعية، واختر ثيمًا، وابدأ التصفح.","Trae tus marcadores, elige un tema y mira qué tal.")}</p><Link href="/download?start=1" className="product-download-button"><WindowsMark size={18}/>{t("Download for Windows","حمّل لويندوز","Descargar para Windows")}</Link></section>
 </div>;
}
