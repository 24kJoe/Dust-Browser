"use client";
import {useEffect,useState} from "react";
import {Bug,RefreshCw} from "lucide-react";
import {Button,Select,SearchField} from "./ui";
import {useSite} from "./site";
import type {ProblemKind,ProblemReport} from "@/lib/problems";
export function AdminProblems({onExpired}:{onExpired:()=>void}){
 const {t,lang}=useSite();
 const [range,setRange]=useState("30"),[version,setVersion]=useState("all"),[query,setQuery]=useState(""),[report,setReport]=useState<ProblemReport|null>(null),[status,setStatus]=useState<"loading"|"ready"|"error">("loading"),[attempt,setAttempt]=useState(0);
 useEffect(()=>{const stop=new AbortController();fetch("/api/admin/problems?days="+range,{credentials:"same-origin",cache:"no-store",signal:stop.signal}).then(async r=>{if(r.status===401)return onExpired();if(!r.ok)throw Error();setReport(await r.json());setStatus("ready")}).catch(e=>{if(e.name!=="AbortError")setStatus("error")});return()=>stop.abort()},[range,attempt,onExpired]);
 const kinds:Record<ProblemKind,string>={stopped:t("Dust ended suddenly","Dust وقف فجأة","Dust se cerró de golpe"),no_start:t("Dust couldn't start","Dust مافتحش","Dust no pudo abrirse"),engine:t("The engine ended","المحرك وقف","El motor se cerró"),window:t("The window's page ended","واجهة النافذة وقفت","La interfaz se cerró"),page:t("A website's page ended","صفحة موقع وقفت","Se cerró una página"),froze:t("Dust froze","Dust هنّج","Dust se bloqueó"),slow_start:t("Slow start","فتح ببطء","Inicio lento"),slow_screen:t("Slow window","واجهة بطيئة","Ventana lenta"),script:t("Mistake in the window","خطأ في الواجهة","Error en la interfaz")};
 const number=(n:number)=>new Intl.NumberFormat(lang).format(n),seconds=(ms:number)=>ms?(ms/1000).toFixed(1)+" s":"—";
 const groups=(report?.groups??[]).filter(g=>(version==="all"||g.versions.includes(version))&&(kinds[g.kind]+" "+g.place).toLowerCase().includes(query.trim().toLowerCase()));
 return <div className="admin-panel">
  <div className="admin-toolbar problems-bar"><SearchField label={t("Search problems","ابحث في المشاكل","Buscar problemas")} value={query} onChange={setQuery}/>
   <Select label={t("Version","الإصدار","Versión")} value={version} onChange={setVersion} options={[{value:"all",label:t("All versions","كل الإصدارات","Todas las versiones")},...(report?.versions??[]).map(v=>({value:v,label:v}))]}/>
   <Select label={t("Date range","الفترة الزمنية","Rango de fechas")} value={range} onChange={v=>{setStatus("loading");setRange(v)}} options={[{value:"7",label:t("Last 7 days","آخر ٧ أيام","Últimos 7 días")},{value:"30",label:t("Last 30 days","آخر ٣٠ يوم","Últimos 30 días")},{value:"90",label:t("Last 90 days","آخر ٩٠ يوم","Últimos 90 días")}]}/>
   <Button onClick={()=>{setStatus("loading");setAttempt(a=>a+1)}}><RefreshCw size={16}/>{t("Refresh","تحديث","Actualizar")}</Button></div>
  {status==="error"&&<p role="alert" className="admin-error">{t("Problems could not be retrieved.","تعذر جلب المشاكل.","No se pudieron obtener los problemas.")}</p>}
  {status==="ready"&&!groups.length&&<div className="admin-empty"><Bug size={28}/><p>{report?.total?t("Nothing matches.","لا توجد نتائج.","Sin resultados."):t("No problems in this period.","لا توجد مشاكل في هذه الفترة.","Sin problemas en este período.")}</p></div>}
  {!!groups.length&&<div className="problems-table"><table><thead><tr><th>{t("Problem","المشكلة","Problema")}</th><th>{t("Times","المرات","Veces")}</th><th>{t("Longest","أطول مدة","Máximo")}</th><th>{t("Versions","الإصدارات","Versiones")}</th><th>{t("Engine and Windows","المحرك وويندوز","Motor y Windows")}</th><th>{t("Last seen","آخر مرة","Última vez")}</th></tr></thead><tbody>{groups.map(g=><tr key={g.kind+g.place}><td><b>{kinds[g.kind]}</b><code dir="ltr">{g.place}</code></td><td>{number(g.count)}</td><td dir="ltr">{seconds(g.worstMs)}</td><td dir="ltr">{g.versions.join(", ")}</td><td dir="ltr"><span>{g.engines.slice(0,3).join(", ")||"—"}</span><small>{g.windows.slice(0,3).join(", ")} · {g.memory.toSorted((a,b)=>a-b).join("/")} GB</small></td><td dir="ltr">{g.lastDay}</td></tr>)}</tbody></table></div>}
 </div>;
}
