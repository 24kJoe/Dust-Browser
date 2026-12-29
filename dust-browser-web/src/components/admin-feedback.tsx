"use client";
import {useCallback,useEffect,useState} from "react";
import {RefreshCw,Star} from "lucide-react";
import {Button} from "./ui";
import {Skeleton} from "./skeleton";
import {useSite} from "./site-context";
type Report={total:number;average:number;by:number[];items:{id:string;stars:number;text:string|null;version:string|null;language:string|null;createdAt:string}[]};
const Stars=({n}:{n:number})=><span className="admin-stars" role="img" aria-label={n+" / 5"}>{[1,2,3,4,5].map(i=><Star key={i} size={15} fill={i<=n?"currentColor":"none"}/>)}</span>;
/** What people wrote in Dust about Dust. */
export function AdminFeedback({onExpired}:{onExpired:()=>void}){
 const {t,lang}=useSite(),[report,setReport]=useState<Report|null>(null),[error,setError]=useState(false);
 const load=useCallback(async()=>{try{const r=await fetch("/api/admin/feedback",{credentials:"same-origin",cache:"no-store"});if(r.status===401)return onExpired();if(!r.ok)throw Error();setReport(await r.json());setError(false)}catch{setError(true)}},[onExpired]);
 useEffect(()=>{void Promise.resolve().then(load)},[load]);
 if(error)return <div className="admin-panel"><p role="alert">{t("This can't be shown now.","لا يمكن عرض هذا الآن.","No se puede mostrar ahora.")}</p><Button onClick={()=>void load()}>{t("Try again","حاول مرة أخرى","Reintentar")}</Button></div>;
 if(!report)return <div className="admin-panel"><Skeleton label={t("Loading…","جاري التحميل…","Cargando…")}/></div>;
 return <div className="admin-panel admin-feedback"><div className="admin-ai-head"><p>{report.total?<><b>{report.average.toLocaleString(lang,{maximumFractionDigits:1})} / 5</b> · {t("Ratings","التقييمات","Valoraciones")}: {report.total}</>:t("No ratings yet.","لا توجد تقييمات بعد.","Aún no hay valoraciones.")}</p><Button onClick={()=>void load()}><RefreshCw size={16}/>{t("Refresh","تحديث","Actualizar")}</Button></div>
 {report.total>0&&<ol>{[5,4,3,2,1].map(s=><li key={s}><span>{s}</span><i style={{inlineSize:report.by[s-1]/Math.max(...report.by)*100+"%"}}/><small>{report.by[s-1]}</small></li>)}</ol>}
 <ul>{report.items.map(i=><li key={i.id}><div><Stars n={i.stars}/><small>{new Date(i.createdAt).toLocaleDateString(lang,{dateStyle:"medium"})}{i.version&&<> · <bdi dir="ltr">{i.version}</bdi></>}</small></div>{i.text&&<p dir="auto">{i.text}</p>}</li>)}</ul></div>;
}
