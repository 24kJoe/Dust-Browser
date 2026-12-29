"use client";
import {useEffect,useState} from "react";
import {Bookmark,Check,Palette,Sparkles} from "lucide-react";
import Link,{useSite} from "./site-context";
import {Button} from "./ui";
import {Skeleton} from "./skeleton";
import {justSignedIn} from "./account";
import {localPath} from "@/lib/locale";
/** Dust opens this page and waits for a key of the account. The key goes to the Dust that shows this page, and is never on the screen. */
export function ConnectPage(){
 const {t,lang}=useSite(),[name,setName]=useState(""),[stage,setStage]=useState<"ask"|"busy"|"done"|"late">("ask"),[error,setError]=useState("");
 useEffect(()=>{fetch("/api/v1/account",{credentials:"same-origin",cache:"no-store"}).then(async r=>{if(r.status===401)return location.replace(localPath("/sign-in",lang)+"?next=/connect");if(!r.ok)throw Error();setName((await r.json()).user.email);
  // Signing in was the answer already. Anybody else is asked first, since a link from another website can lead here.
  if(justSignedIn())void connect()}).catch(()=>setError(t("That didn't work. Try again.","لم ينجح ذلك. حاول مرة أخرى.","No funcionó. Inténtalo de nuevo.")))// eslint-disable-next-line react-hooks/exhaustive-deps
 },[]);
 async function connect(){
  setStage("busy");setError("");
  try{
   const r=await fetch("/api/v1/account/keys",{method:"POST",credentials:"same-origin",headers:{"Content-Type":"application/json"},body:JSON.stringify({name:"Dust"})}),data=await r.json();
   if(!r.ok)throw Error(data?.error?.code);
   // Only Dust knows this kind of address, and only takes it from this website after its own button was pressed.
   location.href="dust-key:"+data.key;setStage("done");setTimeout(()=>setStage("late"),4000);
  }catch(e){setStage("ask");setError((e as Error).message==="TOO_MANY"?t("Ten copies of Dust are connected. Remove one in your account first.","عشر نسخ من Dust مرتبطة. أزل واحدة من حسابك أولًا.","Hay diez Dust conectados. Quita uno en tu cuenta primero."):t("That didn't work. Try again.","لم ينجح ذلك. حاول مرة أخرى.","No funcionó. Inténtalo de nuevo."))}
 }
 if(!name&&!error)return <div className="page account-page"><div className="account-card"><Skeleton label={t("Loading…","جاري التحميل…","Cargando…")}/></div></div>;
 return <div className="page account-page"><div className="account-card connect-card">
  <h1>{stage==="done"||stage==="late"?t("Go back to Dust","ارجع إلى Dust","Vuelve a Dust"):t("Connect this Dust","اربط هذا الـ Dust","Conecta este Dust")}</h1>
  {stage==="late"?<p>{t("If nothing happened, begin in Dust: Settings, Account, Connect.","إن لم يحدث شيء فابدأ من Dust: الإعدادات ثم الحساب ثم ربط.","Si no pasó nada, empieza en Dust: Ajustes, Cuenta, Conectar.")}</p>:<>
  {name&&<p>{t("Account","الحساب","Cuenta")}: <bdi dir="ltr">{name}</bdi></p>}
  <ul><li><Palette size={19}/>{t("Your theme and settings come back on a new computer","الثيم والإعدادات ترجع على أي جهاز جديد","Tu tema y tus ajustes vuelven en otro equipo")}</li><li><Bookmark size={19}/>{t("So do your bookmarks and homepage","وكذلك الإشارات المرجعية والصفحة الرئيسية","También tus marcadores y tu página de inicio")}</li><li><Sparkles size={19}/>{t("The assistant is free","المساعد مجاني","El asistente es gratis")}</li></ul>
  <p className="connect-stays">{t("Passwords, history and open tabs stay on this computer.","تبقى كلمات المرور والسجل والتبويبات المفتوحة على هذا الجهاز.","Las contraseñas, el historial y las pestañas se quedan en este equipo.")}</p></>}
  {error&&<p role="alert" className="form-error">{error} <Link href="/account">{t("Your account","حسابك","Tu cuenta")}</Link></p>}
  {name&&(stage==="ask"||stage==="busy")&&<Button variant="primary" disabled={stage==="busy"} onClick={()=>void connect()}>{t("Connect","ربط","Conectar")}</Button>}
  {stage==="done"&&<p role="status"><Check size={17}/></p>}
 </div></div>;
}
