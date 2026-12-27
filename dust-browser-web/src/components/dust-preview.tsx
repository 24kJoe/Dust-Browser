"use client";
import {Input} from "./ui";

import { useEffect, useState } from "react";
import {Github,Menu,Minus,Square} from "lucide-react";
import {DustIcon} from "./dust-icon";
import { useSite } from "./site";

const scenes = {
  dunes: {mode:1,seed:2.2,colors:["#1d1a35","#c96f4a","#ffd9a0","#3a1a22"],name:"Dunes",ar:"الكثبان"},
  mist: {mode:1,seed:6.8,colors:["#20384a","#7fa7a8","#f4ead2","#0d1f28"],name:"Misty hills",ar:"التلال الضبابية"},
  silk: {mode:0,seed:3.1,colors:["#0b1026","#27407e","#8fb4f2","#f3e9d2"],name:"Silk",ar:"حرير"},
} as const;
type Scene = keyof typeof scenes;
type Mode = "home"|"profiles"|"privacy"|"focus"|"customize";
const profileData = [
 {name:"Personal",ar:"شخصي",initial:"P",color:"#4756c8",scene:"silk",sites:["GitHub","YouTube","Bookmarks"]},
 {name:"Work",ar:"العمل",initial:"W",color:"#a65d42",scene:"dunes",sites:["GitHub","Docs","Bookmarks"]},
 {name:"Study",ar:"الدراسة",initial:"S",color:"#49796e",scene:"mist",sites:["Search","YouTube","Bookmarks"]},
] as const;

function SiteSymbol({name}:{name:string}){
 if(name==="GitHub")return <Github size={23}/>;
 if(name==="YouTube")return <span className="youtube-mark" aria-hidden="true"><i/></span>;
 if(name==="Bookmarks")return <DustIcon name="star" size={22}/>;
 if(name==="Docs")return <DustIcon name="reader" size={22}/>;
 return <DustIcon name="search" size={22}/>;
}
export function DustPreview({initialMode="home",compact=false}:{initialMode?:Mode;compact?:boolean}){
  const {t,lang}=useSite();
  const [mode,setMode]=useState<Mode>(initialMode);
  const [profile,setProfile]=useState(0);
  const [customScene,setCustomScene]=useState<Scene|null>(null);
  const [clock,setClock]=useState(false);
  const [block,setBlock]=useState(true);
  const [track,setTrack]=useState(true);
  const [https,setHttps]=useState(true);
  const [duration,setDuration]=useState(25);
  const [active,setActive]=useState(false);
  const [remaining,setRemaining]=useState(25*60);
  const [now,setNow]=useState<number|null>(null);
  const running=active&&remaining>0;
  useEffect(()=>{if(!running)return;const id=setInterval(()=>setRemaining(v=>Math.max(0,v-1)),1000);return()=>clearInterval(id)},[running]);
  useEffect(()=>{if(!clock)return;const id=setInterval(()=>setNow(Date.now()),1000);return()=>clearInterval(id)},[clock]);
  const timerText=Math.floor(remaining/60)+":"+String(remaining%60).padStart(2,"0");
  const [query,setQuery]=useState("");
  const [selection,setSelection]=useState("");
  const [showMenu,setShowMenu]=useState(false);
  const [dark,setDark]=useState(false);
  const [saved,setSaved]=useState(false);
  const scene=customScene??profileData[profile].scene;
  const p=profileData[profile];
  const modes:[Mode,string,string][]=[["home","Homepage","صفحة البداية"],["profiles","Profiles","الملفات الشخصية"],["privacy","Protection","الحماية"],["focus","Focus mode","وضع التركيز"],["customize","Appearance","المظهر"]];
  function selectProfile(i:number){setProfile(i);setCustomScene(null);setSelection("");setQuery("");setMode("home");}
  function switchMode(next:Mode){setMode(next);setShowMenu(false);}
  return <div className={"native-demo"+(compact?" native-demo-compact":"")}>
   <div className="native-window" dir="ltr" data-demo-theme={dark?"dark":"light"}>
    <div className="native-strip">
      <div className="native-profiles" role="group" aria-label={t("Profile previews","معاينات الملفات الشخصية")}>{profileData.map((item,i)=><button key={item.name} style={{"--profile-color":item.color} as React.CSSProperties} className={profile===i?"selected":""} onClick={()=>selectProfile(i)} aria-pressed={profile===i}><span>{item.initial}</span><b>{t(item.name,item.ar)}</b></button>)}</div>
      <div className="native-tab"><DustIcon name="home" size={15}/><span>{t("New tab","تبويب جديد")}</span><button title={t("Return to new tab","العودة لتبويب جديد")} aria-label={t("Return to new tab","العودة لتبويب جديد")} onClick={()=>{setMode("home");setQuery("");setSelection("")}}><DustIcon name="close" size={14}/></button></div>
      <button aria-label={t("New tab preview","معاينة تبويب جديد")} className="native-new" onClick={()=>{setMode("home");setQuery("");setSelection("")}}><DustIcon name="add" size={17}/></button>
      {running&&<span className="native-focus-chip"><DustIcon name="history" size={13}/>{timerText}</span>}
      <div className="native-window-controls" aria-hidden="true"><Minus size={14}/><Square size={12}/><DustIcon name="close" size={15}/></div>
    </div>
    <div className="native-toolbar">
      <div className="native-toolbar-left"><span aria-hidden="true"><DustIcon name="back" size={17}/></span><span aria-hidden="true"><DustIcon name="forward" size={17}/></span><button aria-label={t("Reset demo","إعادة المعاينة")} onClick={()=>{setQuery("");setSelection("");setMode("home")}}><DustIcon name="reload" size={17}/></button><button aria-label={t("Home","الرئيسية")} onClick={()=>setMode("home")}><DustIcon name="home" size={17}/></button></div>
      <div className="native-address"><DustIcon name="globe" size={15}/><span>{mode==="home"?"":mode==="focus"?"dust://focus":mode==="privacy"?"dust://settings/privacy":mode==="profiles"?"dust://profiles":"dust://settings/appearance"}</span><button aria-pressed={saved} aria-label={t("Toggle demo bookmark","تبديل إشارة المعاينة")} onClick={()=>setSaved(!saved)}><DustIcon name={saved?"star-on":"star"} size={16}/></button></div>
      <div className="native-actions"><button onClick={()=>switchMode("privacy")} aria-label={t("Protection preview","معاينة الحماية")}><DustIcon name="shield" size={18}/></button><button onClick={()=>switchMode("focus")} aria-label={t("Focus preview","معاينة التركيز")}><DustIcon name="history" size={17}/></button><button onClick={()=>switchMode("profiles")} aria-label={t("Profiles preview","معاينة الملفات")}><DustIcon name="people" size={18}/></button><button onClick={()=>setShowMenu(!showMenu)} aria-expanded={showMenu} aria-label={t("Demo menu","قائمة المعاينة")}><Menu size={18}/></button></div>
      {showMenu&&<div className="native-menu">{modes.map(([id,en,ar])=><button key={id} onClick={()=>switchMode(id)}>{t(en,ar)}</button>)}</div>}
    </div>
    <div className="native-view">
      <div className="native-bg scene-stack" aria-hidden="true">{(Object.keys(scenes) as Scene[]).map(name=><span key={name} className="scene-layer" data-scene={name} data-active={scene===name}/>)}</div>
      <div className="native-home" dir={t("ltr","rtl")}>
       {clock&&now!==null&&<div className="native-clock"><span>{new Date(now).toLocaleTimeString(lang==="ar"?"ar-EG":lang==="es"?"es-ES":"en-US",{hour:"numeric",minute:"2-digit"})}</span><small>{new Date(now).toLocaleDateString(lang==="ar"?"ar-EG":lang==="es"?"es-ES":"en-US",{weekday:"long",month:"long",day:"numeric"})}</small></div>}
       <form className="native-search" onSubmit={e=>{e.preventDefault();if(query.trim())setSelection(t("Preview only: no external navigation.","معاينة فقط: لا يتم فتح مواقع خارجية."))}}><DustIcon name="search" size={20}/><Input aria-label={t("Demo web search","بحث الويب التجريبي")} value={query} onChange={e=>{setQuery(e.target.value);setSelection("")}} placeholder={t("Search or enter website name","ابحث أو اكتب عنوان موقع")}/>{query&&<button type="button" aria-label={t("Clear","مسح")} onClick={()=>{setQuery("");setSelection("")}}><DustIcon name="close" size={16}/></button>}</form>
       <div className="native-sites">{p.sites.map(name=><button key={name} className="native-site" onClick={()=>{setQuery(name);setSelection(t("Preview only: shortcuts do not open websites.","المعاينة فقط: الاختصارات لا تفتح مواقع."))}}><span className="native-face"><SiteSymbol name={name}/></span><small>{name==="Bookmarks"?t("Bookmarks","الإشارات المرجعية","Marcadores"):name==="Docs"?t("Documentation","التوثيق","Documentación"):name==="Search"?t("Search","بحث","Buscar"):name}</small></button>)}<button className="native-site" onClick={()=>switchMode("customize")}><span className="native-face"><DustIcon name="add" size={24}/></span><small>{t("Add","إضافة")}</small></button></div>
       {selection&&<p className="native-preview-notice" role="status">{selection}</p>}
      </div>
      <button className="native-customize" onClick={()=>switchMode(mode==="customize"?"home":"customize")}><DustIcon name="settings" size={16}/>{t("Customize","تخصيص")}</button>
      {mode!=="home"&&<aside key={mode} className="native-panel" dir={t("ltr","rtl")} aria-label={t("Demo feature panel","لوحة معاينة الميزة")}><div className="native-panel-head"><strong>{t(modes.find(m=>m[0]===mode)![1],modes.find(m=>m[0]===mode)![2])}</strong><button onClick={()=>setMode("home")} aria-label={t("Close panel","إغلاق اللوحة")}><DustIcon name="close" size={17}/></button></div>
       {mode==="profiles"&&<><p>{t("Switch between separate browsing profiles.","تنقّل بين ملفات تصفح مستقلة.")}</p>{profileData.map((pr,i)=><button key={pr.name} className="native-profile-list" onClick={()=>selectProfile(i)}><span style={{background:pr.color}}>{pr.initial}</span><strong>{t(pr.name,pr.ar)}</strong>{profile===i&&<DustIcon name="check" size={16}/>}</button>)}</>}
       {mode==="privacy"&&<><p>{t("Site protection controls","إعدادات حماية المواقع")}</p>{[[t("Block ads","حظر الإعلانات"),block,setBlock],[t("Tracking prevention","منع التتبع"),track,setTrack],[t("HTTPS-first","اتصال HTTPS أولًا"),https,setHttps]].map(([label,v,set])=><button key={label as string} className="native-setting" role="switch" aria-checked={v as boolean} onClick={()=> (set as (b:boolean)=>void)(!v)}><span>{label as string}</span><i className={v?"on":""}><b/></i></button>)}<p className="native-panel-note"><DustIcon name="lock" size={14}/>{t("Demonstration of local controls","معاينة لإعدادات محلية")}</p></>}
       {mode==="focus"&&<><p>{t("Choose a duration for your focus session.","اختر مدة جلسة التركيز.")}</p><div className="native-duration">{[15,25,50,90].map(n=><button key={n} onClick={()=>{setDuration(n);setRemaining(n*60);setActive(false)}} aria-pressed={duration===n}>{n}m</button>)}</div><div className="native-focus-time">{timerText}</div><button className="native-primary" onClick={()=>{if(running){setActive(false);setRemaining(duration*60)}else{setRemaining(duration*60);setActive(true)}}}>{running?t("Leave session","إنهاء الجلسة"):t("Start session","ابدأ الجلسة")}</button><p className="native-panel-note">{t("The timer runs in this website demo; it does not control your desktop.","المؤقت يعمل في معاينة الموقع فقط ولا يتحكم في تطبيق الكمبيوتر.")}</p></>}
       {mode==="customize"&&<><p>{t("Background","الخلفية")}</p><div className="native-colors">{(Object.keys(scenes) as Scene[]).map(s=><button key={s} data-scene={s} aria-pressed={scene===s} onClick={()=>setCustomScene(s)}>{t(scenes[s].name,scenes[s].ar)}{scene===s&&<DustIcon name="check" size={15}/>}</button>)}</div><button className="native-setting" role="switch" aria-checked={clock} onClick={()=>{setClock(!clock);setNow(Date.now())}}><span>{t("Clock and date","الساعة والتاريخ")}</span><i className={clock?"on":""}><b/></i></button><button className="native-setting" role="switch" aria-checked={dark} onClick={()=>setDark(!dark)}><span>{t("Dark appearance","المظهر الداكن")}</span><i className={dark?"on":""}><b/></i></button></>}
      </aside>}
    </div>
   </div>
   <div className="native-demo-bottom"><div className="native-demo-nav" role="group" aria-label={t("Explore the preview","استكشف المعاينة")}>{modes.map(([id,en,ar])=><button key={id} aria-pressed={mode===id} onClick={()=>switchMode(id)}>{t(en,ar)}</button>)}</div><span className="native-legend">{t("Interactive browser preview","معاينة تفاعلية للمتصفح")}</span></div>
  </div>;
}
export function WindowsMark({size=17}:{size?:number}){return <span className="windows-mark" style={{width:size,height:size}} aria-hidden="true"><i/><i/><i/><i/></span>}
