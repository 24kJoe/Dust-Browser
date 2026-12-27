"use client";
import {useEffect,useRef,useState,useSyncExternalStore,type ReactNode} from "react";
import {flushSync} from "react-dom";
import {usePathname} from "next/navigation";
import Link,{Context,useSite} from "./site-context";
import {barePath,localPath,readPath} from "@/lib/locale";
import {Moon,Sun,Menu,X,ChevronDown,Layers3,ShieldCheck,Palette,Timer,KeyRound,Download,RefreshCw,BookOpen,Sparkles} from "lucide-react";
import {DustIcon} from "./dust-icon";
import {Select} from "./ui";
import {preferredLanguage,type Language} from "@/lib/browser-data";
import {translate} from "@/lib/i18n";
const languages=[{id:"en",label:"English",short:"EN"},{id:"ar",label:"العربية",short:"ع"},{id:"es",label:"Español",short:"ES"}] as const;
export {useSite};
export function Brand(){return <span className="brand" dir="ltr"><span className="brand-mark" aria-hidden="true"><i/><i/><i/></span><span>dust<span className="brand-dot">.</span></span></span>}
let localLang:Language|undefined,localTheme:string|undefined;
function readPreferences(){let lang=localLang,theme=localTheme;try{const saved=localStorage.getItem("dust-lang");if(saved==="ar"||saved==="en"||saved==="es")lang=saved;theme=localStorage.getItem("dust-theme")||theme}catch{}return (lang??preferredLanguage(navigator.languages))+":"+(theme??(window.matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light"))}
function subscribePreferences(listener:()=>void){const media=window.matchMedia("(prefers-color-scheme: dark)");window.addEventListener("dust-preferences",listener);window.addEventListener("storage",listener);window.addEventListener("languagechange",listener);media.addEventListener("change",listener);return()=>{window.removeEventListener("dust-preferences",listener);window.removeEventListener("storage",listener);window.removeEventListener("languagechange",listener);media.removeEventListener("change",listener)}}
/** `lang` is the language of the address. Without it (the administration, an unknown address) the person's own choice counts. */
export function SiteProvider({lang:given,children}:{lang?:Language;children:ReactNode}){
 const path=usePathname();
 const preference=useSyncExternalStore(subscribePreferences,readPreferences,()=> "en:light");
 const here=readPath(path).lang,lang=given??(here==="en"?preference.split(":")[0] as Language:here),dark=preference.endsWith(":dark");
 useEffect(()=>{document.documentElement.lang=lang;document.documentElement.dir=lang==="ar"?"rtl":"ltr";document.documentElement.dataset.theme=dark?"dark":"light";},[lang,dark]);
 function setLang(value:Language){localLang=value;try{localStorage.setItem("dust-lang",value)}catch{}if(given)window.location.assign(localPath(barePath(path),value)+window.location.search+window.location.hash);else window.dispatchEvent(new Event("dust-preferences"))}
 function toggleTheme(){
  const next=dark?"light":"dark";const update=()=>{localTheme=next;try{localStorage.setItem("dust-theme",next)}catch{}document.documentElement.dataset.theme=next;flushSync(()=>window.dispatchEvent(new Event("dust-preferences")))};
  if(window.matchMedia("(prefers-reduced-motion: reduce)").matches){update();return}
  if(typeof document.startViewTransition==="function"&&document.documentElement.dataset.themeTransition!=="true"){
   document.documentElement.dataset.themeTransition="true";document.startViewTransition(update).finished.catch(()=>{}).finally(()=>{delete document.documentElement.dataset.themeTransition});return;
  }
  document.documentElement.dataset.themeFallback="true";update();window.setTimeout(()=>{delete document.documentElement.dataset.themeFallback},240);
 }
 return <Context.Provider value={{lang,t:(en,ar,es)=>translate(lang,en,ar,es),setLang,dark,toggleTheme}}>{children}</Context.Provider>
}
function LanguagePicker(){const {lang,t,setLang}=useSite();return <Select compact label={t("Change language","تغيير اللغة","Cambiar idioma")} value={lang} onChange={v=>setLang(v as Language)} options={languages.map(l=>({value:l.id,label:l.label}))}/>}
function NavGroup({label,links,active,onNavigate}:{label:string;links:{href:string;title:string;icon:typeof Layers3}[];active:boolean;onNavigate:()=>void}){
 const [open,setOpen]=useState(false);const root=useRef<HTMLDivElement>(null),trigger=useRef<HTMLButtonElement>(null);
 useEffect(()=>{if(!open)return;function close(e:PointerEvent){if(!root.current?.contains(e.target as Node))setOpen(false)}function key(e:KeyboardEvent){if(e.key==="Escape"){setOpen(false);trigger.current?.focus()}}document.addEventListener("pointerdown",close);document.addEventListener("keydown",key);return()=>{document.removeEventListener("pointerdown",close);document.removeEventListener("keydown",key)}},[open]);
 return <div ref={root} className="nav-group" onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget as Node))setOpen(false)}}><button ref={trigger} type="button" className={"nav-group-trigger "+(active?"active":"")} aria-expanded={open} onClick={()=>setOpen(v=>!v)}>{label}<ChevronDown size={15} className={open?"turned":""}/></button>{open&&<div className="nav-group-popover">{links.map(({href,title,icon:Icon})=><Link href={href} key={href} onClick={()=>{setOpen(false);onNavigate()}}><Icon size={19}/>{title}</Link>)}</div>}</div>
}
export function Header(){
 const {t,dark,toggleTheme}=useSite();const path=barePath(usePathname());const [open,setOpen]=useState(false);
 useEffect(()=>{const update=()=>{document.documentElement.dataset.scrolled=String(window.scrollY>48)};update();window.addEventListener("scroll",update,{passive:true});return()=>window.removeEventListener("scroll",update)},[path]);
 const nav=[["/blog",t("Blog","المدونة","Blog")],["/help",t("Help","المساعدة","Ayuda")]];
 return <header className="header"><div className="nav-shell"><Link href="/" aria-label={t("Dust home","صفحة Dust الرئيسية","Inicio de Dust")} className="logo"><Brand/></Link><nav aria-label={t("Main navigation","التنقل الرئيسي","Navegación principal")} className={open?"nav-links opened":"nav-links"}><NavGroup active={["/features","/personalization","/productivity","/privacy-protection","/passwords-extensions"].includes(path.replace(/\/$/,""))} label={t("Features","المميزات","Funciones")} onNavigate={()=>setOpen(false)} links={[{href:"/features",title:t("All features","كل المميزات","Todas las funciones"),icon:Layers3},{href:"/personalization",title:t("Personalization","التخصيص","Personalización"),icon:Palette},{href:"/productivity",title:t("Productivity","الإنتاجية","Productividad"),icon:Timer},{href:"/privacy-protection",title:t("Privacy & protection","الخصوصية والحماية","Privacidad y protección"),icon:ShieldCheck},{href:"/passwords-extensions",title:t("Passwords & extensions","كلمات المرور والإضافات","Contraseñas y extensiones"),icon:KeyRound}]}/><NavGroup active={["/download","/whats-new","/updates","/releases","/system-requirements"].includes(path.replace(/\/$/,""))} label={t("Releases","الإصدارات","Versiones")} onNavigate={()=>setOpen(false)} links={[{href:"/download",title:t("Download center","مركز التحميل","Centro de descargas"),icon:Download},{href:"/whats-new",title:t("What's new","الجديد","Novedades"),icon:Sparkles},{href:"/system-requirements",title:t("System requirements","متطلبات النظام","Requisitos del sistema"),icon:Layers3},{href:"/updates",title:t("Updates","التحديثات","Actualizaciones"),icon:RefreshCw},{href:"/releases",title:t("Release notes","الإصدارات","Notas de versión"),icon:BookOpen}]}/>{nav.map(([href,label])=><Link key={href} href={href} onClick={()=>setOpen(false)} className={path===href||path.startsWith(href+"/")?"active":""} aria-current={path===href||path.startsWith(href+"/")?"page":undefined}>{label}</Link>)}</nav><div className="nav-actions"><LanguagePicker/><button className="icon-btn theme-btn" onClick={toggleTheme} aria-label={dark?t("Light theme","المظهر الفاتح","Tema claro"):t("Dark theme","المظهر الداكن","Tema oscuro")}><span key={dark?"sun":"moon"} className="theme-icon">{dark?<Sun size={19}/>:<Moon size={19}/>}</span></button><Link href="/download" className="button primary nav-download">{t("Get Dust","حمّل Dust","Obtener Dust")}<DustIcon name="download" size={17}/></Link><button className="icon-btn menu-btn" aria-label={open?t("Close menu","إغلاق القائمة","Cerrar menú"):t("Open menu","فتح القائمة","Abrir menú")} aria-expanded={open} onClick={()=>setOpen(!open)}>{open?<X/>:<Menu/>}</button></div></div></header>
}
const footerGroups=[{en:"Product",ar:"المنتج",links:[["Features","المميزات","/features"],["Download","التحميل","/download"],["What's new","الجديد","/whats-new"],["Release notes","الإصدارات","/releases"],["Roadmap","خارطة الطريق","/roadmap"],["System requirements","متطلبات النظام","/system-requirements"],["Updates","التحديثات","/updates"]]},{en:"Resources",ar:"الموارد",links:[["Blog","المدونة","/blog"],["Documentation","التوثيق","/docs"],["Help center","المساعدة","/help"],["Report an issue","أبلغ عن مشكلة","/help/report"],["System status","حالة النظام","/status"]]},{en:"Dust",ar:"Dust",links:[["About","عن Dust","/about"],["Security","الأمان","/security"],["Privacy","الخصوصية","/privacy"],["Terms","الشروط","/terms"],["Accessibility","إمكانية الوصول","/accessibility"],["Contact","التواصل","/contact"]]}];
export function Footer(){const {t}=useSite();return <footer className="footer"><div className="footer-inner"><div className="footer-brand"><Link href="/"><Brand/></Link><p>{t("An independent browser for Windows.","متصفح مستقل لويندوز.","Un navegador independiente para Windows.")}</p></div>{footerGroups.map(g=><div className="footer-group" key={g.en}><strong>{t(g.en,g.ar)}</strong>{g.links.map(([en,ar,href])=><Link key={href} href={href}>{t(en,ar)}</Link>)}</div>)}</div><div className="footer-bottom"><span>© {new Date().getFullYear()} Dust Browser</span><span>Windows · Rust · WebView2</span></div></footer>}
export function SkipLink(){const {t}=useSite();return <a href="#main" className="skip">{t("Skip to content","انتقل إلى المحتوى","Saltar al contenido")}</a>}

export function PublicHeader(){const path=usePathname();return path==="/admin"||path==="/admin/"?null:<Header/>}
export function PublicFooter(){const path=usePathname();return path==="/admin"||path==="/admin/"?null:<Footer/>}
