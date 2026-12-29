"use client";
import {useCallback,useEffect,useState} from "react";
import {RefreshCw} from "lucide-react";
import {Button} from "./ui";
import {Skeleton} from "./skeleton";
import {useSite} from "./site-context";
type Item={id:string;name:string;plan:"free"|"trial"|"paid";variable:string;hasKey:boolean;used:boolean;models:string[];resting:boolean;reason:string|null;until:string|null;answered:number;failed:number};
type Report={today:number;most:number;paid:boolean;items:Item[]};
/** Which services answer. The keys are never sent here, only whether there is one. */
export function AdminAi({onExpired}:{onExpired:()=>void}){
 const {t,lang}=useSite(),[report,setReport]=useState<Report|null>(null),[error,setError]=useState(false);
 const load=useCallback(async(id?:string)=>{try{const r=await fetch("/api/admin/ai",{credentials:"same-origin",cache:"no-store",...(id?{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({id})}:{})});if(r.status===401)return onExpired();if(!r.ok)throw Error();setReport(await r.json());setError(false)}catch{setError(true)}},[onExpired]);
 useEffect(()=>{void Promise.resolve().then(()=>load())},[load]);
 if(error)return <div className="admin-panel"><p role="alert">{t("This can't be shown now.","لا يمكن عرض هذا الآن.","No se puede mostrar ahora.")}</p><Button onClick={()=>void load()}>{t("Try again","حاول مرة أخرى","Reintentar")}</Button></div>;
 if(!report)return <div className="admin-panel"><Skeleton label={t("Loading…","جاري التحميل…","Cargando…")}/></div>;
 const why:Record<string,string>={key:t("The key is refused","المفتاح مرفوض","Clave rechazada"),credit:t("Nothing left on the account","انتهى الرصيد","Sin saldo"),limit:t("Limit reached","وصل إلى الحد","Límite alcanzado"),model:t("The model is gone","النموذج لم يعد موجودًا","El modelo ya no existe"),busy:t("Busy or not reachable","مشغول أو لا يمكن الوصول إليه","Ocupado o inaccesible"),empty:t("Gave no answer","لم يعطِ إجابة","No dio respuesta")};
 const plan={free:t("Free","مجاني","Gratis"),trial:t("Trial credit","رصيد تجريبي","Crédito de prueba"),paid:t("Paid","مدفوع","De pago")};
 const state=(i:Item)=>!i.hasKey?t("No key","لا يوجد مفتاح","Sin clave"):!i.used?i.plan==="paid"&&!report.paid?t("Off, as it costs money","متوقف لأنه مدفوع","Apagado, porque cuesta dinero"):t("Not set up fully","الإعداد غير مكتمل","Configuración incompleta"):i.resting?why[i.reason??"busy"]+" · "+t("again at","يعود","vuelve a las")+" "+new Date(i.until!).toLocaleTimeString(lang,{hour:"2-digit",minute:"2-digit"}):t("Answers","يجيب","Responde");
 return <div className="admin-panel admin-ai"><div className="admin-ai-head"><p>{t("Answers today","إجابات اليوم","Respuestas de hoy")}: <b>{report.today} / {report.most}</b></p><Button onClick={()=>void load()}><RefreshCw size={16}/>{t("Refresh","تحديث","Actualizar")}</Button></div>
 <ul>{report.items.map(i=><li key={i.id} data-state={!i.used?"off":i.resting?"rest":"on"}><i aria-hidden="true"/><div><b dir="ltr">{i.name}</b><small>{plan[i.plan]} · <span dir="ltr">{i.hasKey?i.models.join(", "):i.variable}</span></small></div><span>{state(i)}</span><span className="admin-ai-count">{i.answered} ✓ · {i.failed} ✕</span>{i.resting&&<Button onClick={()=>void load(i.id)}>{t("Ask again now","جرّبه الآن","Probar ahora")}</Button>}</li>)}</ul></div>;
}
