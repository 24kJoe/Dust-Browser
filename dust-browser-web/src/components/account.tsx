"use client";
import {useEffect,useState,useSyncExternalStore,type FormEvent} from "react";
import {useRouter} from "next/navigation";
import {LogOut,Monitor,Settings2,Trash2} from "lucide-react";
import Link,{useSite} from "./site-context";
import {Button,Dialog,Input} from "./ui";
import {Skeleton} from "./skeleton";
import {PictureButton} from "./picture-button";
import {nextPath} from "@/lib/next-path";
import {localPath} from "@/lib/locale";
type Failure=Error&{status?:number;code?:string};
async function call<T>(url:string,method="GET",body?:unknown):Promise<T>{
 const r=await fetch(url,{method,credentials:"same-origin",cache:"no-store",...(body===undefined?{}:{headers:{"Content-Type":"application/json"},body:JSON.stringify(body)})}),data=await r.json().catch(()=>null);
 if(!r.ok)throw Object.assign(new Error(),{status:r.status,code:data?.error?.code??data?.code});
 return data as T;
}
const still=()=>()=>{},ask=(name:string)=>new URLSearchParams(location.search).get(name);
/** The marks of Google and GitHub, drawn here so that nothing is loaded from them. */
const Google=()=><svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="#4285F4" d="M23 12.3c0-.8-.1-1.6-.2-2.3H12v4.4h6.200a5.300 5.300 0 0 1-2.300 3.500v2.900h3.700c2.200-2 3.400-5 3.400-8.500z"/><path fill="#34A853" d="M12 23.500c3.100 0 5.700-1 7.600-2.800l-3.700-2.900c-1 .7-2.300 1.100-3.900 1.100-3 0-5.500-2-6.400-4.700H1.800v3A11.500 11.500 0 0 0 12 23.500z"/><path fill="#FBBC05" d="M5.600 14.200a6.900 6.900 0 0 1 0-4.400v-3H1.800a11.500 11.500 0 0 0 0 10.400z"/><path fill="#EA4335" d="M12 5.100c1.700 0 3.200.6 4.400 1.700l3.300-3.300A11.500 11.500 0 0 0 1.800 6.800l3.800 3C6.500 7.100 9 5.100 12 5.100z"/></svg>;
const Github=()=><svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path fill="currentColor" d="M12 .6a11.500 11.500 0 0 0-3.600 22.400c.6.100.8-.200.800-.600v-2c-3.200.7-3.900-1.500-3.900-1.500-.500-1.300-1.300-1.700-1.300-1.700-1-.700.100-.700.100-.700 1.200.100 1.800 1.200 1.800 1.200 1 1.800 2.700 1.300 3.400 1 .100-.800.400-1.300.700-1.600-2.600-.300-5.200-1.300-5.200-5.700 0-1.300.400-2.300 1.200-3.100-.100-.300-.500-1.500.100-3.100 0 0 1-.300 3.200 1.200a11 11 0 0 1 5.800 0c2.200-1.500 3.200-1.200 3.200-1.200.600 1.600.200 2.800.100 3.100.700.800 1.200 1.800 1.200 3.100 0 4.400-2.700 5.400-5.300 5.700.400.400.800 1.100.800 2.100v3.200c0 .400.200.700.800.600A11.500 11.500 0 0 0 12 .6z"/></svg>;
/** A password that can be looked at while it is typed. */
function Password({value,onChange,fresh}:{value:string;onChange:(v:string)=>void;fresh:boolean}){
 const {t}=useSite(),[seen,setSeen]=useState(false);
 return <span className="account-password"><Input type={seen?"text":"password"} dir="ltr" value={value} minLength={fresh?12:undefined} maxLength={128} autoComplete={fresh?"new-password":"current-password"} required spellCheck={false} onChange={e=>onChange(e.target.value)}/><button type="button" aria-pressed={seen} onClick={()=>setSeen(!seen)}>{seen?t("Hide","إخفاء","Ocultar"):t("Show","إظهار","Mostrar")}</button></span>;
}
/** Dust opened the page that connects it. After signing in there is nothing left to press. */
const CONNECTS="dust-connects",toConnect=(next:string)=>/(^|\/)connect$/.test(next);
export const justSignedIn=()=>{try{const was=sessionStorage.getItem(CONNECTS);sessionStorage.removeItem(CONNECTS);return was==="1"}catch{return false}};
export function SignInPage(){
 const {t,lang}=useSite(),wanted=useSyncExternalStore(still,()=>ask("next"),()=>null),problem=useSyncExternalStore(still,()=>ask("error"),()=>null),changed=useSyncExternalStore(still,()=>ask("changed"),()=>null);
 const next=localPath(nextPath(wanted),lang);
 const [ways,setWays]=useState<{ready:boolean;google:boolean;github:boolean;reset:boolean}|null>(null),[turned,setTurned]=useState<boolean|null>(null),[email,setEmail]=useState(""),[password,setPassword]=useState(""),[busy,setBusy]=useState(false),[error,setError]=useState("");
 // Who comes from Dust for the first time has no account yet.
 const connects=toConnect(next),fresh=turned??connects;
 const remember=()=>{if(connects)try{sessionStorage.setItem(CONNECTS,"1")}catch{/* Then there is one more button to press. */}};
 useEffect(()=>{call<NonNullable<typeof ways>>("/api/v1/account/ways").then(setWays,()=>setWays({ready:false,google:false,github:false,reset:false}))},[]);
 async function submit(e:FormEvent){e.preventDefault();setBusy(true);setError("");
  try{await call("/api/auth/"+(fresh?"sign-up":"sign-in")+"/email","POST",fresh?{name:email.split("@")[0].slice(0,80),email,password}:{email,password});remember();location.assign(next)}
  catch(x){const f=x as Failure;setBusy(false);setError(f.status===429?t("Too many attempts. Try again later.","محاولات كثيرة. حاول لاحقًا.","Demasiados intentos. Inténtalo más tarde."):fresh?t("The account wasn't made. If you already have one, sign in instead.","لم يُنشأ الحساب. إن كان لديك حساب فسجّل الدخول.","No se creó la cuenta. Si ya tienes una, inicia sesión."):f.status===401?t("The address or the password is wrong.","البريد أو كلمة المرور غير صحيحة.","El correo o la contraseña no son correctos."):t("Signing in isn't possible now. Try again.","لا يمكن تسجيل الدخول الآن. حاول مرة أخرى.","No se puede iniciar sesión ahora. Inténtalo de nuevo."))}}
 async function through(provider:"google"|"github"){setBusy(true);setError("");try{const {url}=await call<{url:string}>("/api/auth/sign-in/social","POST",{provider,next,from:localPath("/sign-in",lang)});remember();location.assign(url)}catch{setBusy(false);setError(t("Signing in isn't possible now. Try again.","لا يمكن تسجيل الدخول الآن. حاول مرة أخرى.","No se puede iniciar sesión ahora. Inténtalo de nuevo."))}}
 const shown=error||(problem?problem==="account_not_linked"?t("This address already has an account with a password. Sign in with it.","لهذا البريد حساب بكلمة مرور. سجّل الدخول بها.","Ese correo ya tiene una cuenta con contraseña. Inicia sesión con ella."):t("Signing in was not finished. Try again.","لم يكتمل تسجيل الدخول. حاول مرة أخرى.","No se completó el inicio de sesión. Inténtalo de nuevo."):"");
 return <div className="page account-page"><div className="account-card"><h1>{fresh?t("Make an account","أنشئ حسابًا","Crea una cuenta"):t("Sign in","تسجيل الدخول","Iniciar sesión")}</h1>
  {connects&&<p>{t("Your theme, settings and bookmarks stay with you, and the assistant is free.","يبقى الثيم والإعدادات والإشارات المرجعية معك، والمساعد مجاني.","Tu tema, tus ajustes y tus marcadores se quedan contigo, y el asistente es gratis.")}</p>}
  {changed==="1"&&!error&&<p role="status">{t("Your password is changed. Sign in with the new one.","تم تغيير كلمة المرور. سجّل الدخول بالجديدة.","Tu contraseña ha cambiado. Inicia sesión con la nueva.")}</p>}
  {!ways?<Skeleton label={t("Loading…","جاري التحميل…","Cargando…")}/>:!ways.ready?<p>{t("Accounts are not available right now.","الحسابات غير متاحة الآن.","Las cuentas no están disponibles ahora.")}</p>:<>
  {(ways.google||ways.github)&&<><div className="account-ways">{ways.google&&<Button disabled={busy} onClick={()=>void through("google")}><Google/>{t("Continue with Google","المتابعة بحساب Google","Continuar con Google")}</Button>}{ways.github&&<Button disabled={busy} onClick={()=>void through("github")}><Github/>{t("Continue with GitHub","المتابعة بحساب GitHub","Continuar con GitHub")}</Button>}</div><p className="account-or"><span>{t("or","أو","o")}</span></p></>}
  <form onSubmit={submit}><label>{t("Email address","البريد الإلكتروني","Correo electrónico")}<Input type="email" dir="ltr" value={email} maxLength={254} autoComplete={fresh?"email":"username"} required onChange={e=>setEmail(e.target.value)}/></label><label>{t("Password","كلمة المرور","Contraseña")}<Password value={password} onChange={setPassword} fresh={fresh}/>{fresh&&<small>{t("12 characters or more","12 حرفًا أو أكثر","12 caracteres o más")}</small>}</label>{!fresh&&ways.reset&&<Link className="account-forgot" href="/reset-password">{t("Forgot your password?","نسيت كلمة المرور؟","¿Olvidaste tu contraseña?")}</Link>}{shown&&<p role="alert" className="form-error">{shown}</p>}<Button variant="primary" type="submit" disabled={busy}>{fresh?t("Make account","إنشاء الحساب","Crear cuenta"):t("Sign in","تسجيل الدخول","Iniciar sesión")}</Button></form>
  <p className="account-turn">{fresh?t("Already have an account?","لديك حساب؟","¿Ya tienes una cuenta?"):t("New here?","جديد هنا؟","¿Eres nuevo?")} <button type="button" onClick={()=>{setTurned(!fresh);setError("")}}>{fresh?t("Sign in","سجّل الدخول","Inicia sesión"):t("Make an account","أنشئ حسابًا","Crea una cuenta")}</button></p></>}
 </div></div>;
}
/** Asks for the address, and with the link from the letter for the new password. */
export function ResetPage(){
 const {t,lang}=useSite(),token=useSyncExternalStore(still,()=>decodeURIComponent(location.hash.slice(1)),()=>null);
 const [email,setEmail]=useState(""),[password,setPassword]=useState(""),[busy,setBusy]=useState(false),[sent,setSent]=useState(false),[error,setError]=useState(""),[old,setOld]=useState(false);
 const failed=(f:Failure)=>setError(f.status===429?t("Too many attempts. Try again later.","محاولات كثيرة. حاول لاحقًا.","Demasiados intentos. Inténtalo más tarde."):t("That didn't work. Try again.","لم ينجح ذلك. حاول مرة أخرى.","No funcionó. Inténtalo de nuevo."));
 async function submit(e:FormEvent){e.preventDefault();setBusy(true);setError("");
  try{
   if(token&&!old){await call("/api/auth/reset-password","POST",{newPassword:password,token});location.assign(localPath("/sign-in",lang)+"?changed=1");return}
   await call("/api/auth/request-password-reset","POST",{email,lang});setSent(true);
  }catch(x){const f=x as Failure;if(f.code==="INVALID_TOKEN"||f.code==="INVALID_BODY"&&token&&!old){setOld(true);setError(t("This link was used or is too old. Ask for a new one.","هذا الرابط استُخدم أو انتهت مدته. اطلب رابطًا جديدًا.","Este enlace ya se usó o caducó. Pide uno nuevo."))}else failed(f)}
  setBusy(false);
 }
 const anew=!!token&&!old;
 return <div className="page account-page"><div className="account-card"><h1>{sent?t("Look at your mail","افتح بريدك","Mira tu correo"):anew?t("Choose a new password","اختر كلمة مرور جديدة","Elige una nueva contraseña"):t("Forgot your password?","نسيت كلمة المرور؟","¿Olvidaste tu contraseña?")}</h1>
  {token===null?<Skeleton label={t("Loading…","جاري التحميل…","Cargando…")}/>:sent?<p role="status">{t("If there is an account with this address, a link is on its way. It works for one hour. Look among unwanted mail too.","إن كان لهذا البريد حساب فالرابط في الطريق إليك، ويعمل لمدة ساعة. انظر في البريد غير المرغوب أيضًا.","Si hay una cuenta con este correo, el enlace va en camino. Funciona durante una hora. Mira también en el correo no deseado.")}</p>:<>
  <p>{anew?t("You will be signed out everywhere, and Dust has to be connected again.","سيتم تسجيل خروجك من كل مكان، وتحتاج إلى ربط Dust من جديد.","Se cerrará tu sesión en todas partes y tendrás que conectar Dust de nuevo."):t("Type your address and we send you a link.","اكتب بريدك وسنرسل لك رابطًا.","Escribe tu correo y te enviamos un enlace.")}</p>
  <form onSubmit={submit}>{anew?<label>{t("New password","كلمة المرور الجديدة","Nueva contraseña")}<Password value={password} onChange={setPassword} fresh/><small>{t("12 characters or more","12 حرفًا أو أكثر","12 caracteres o más")}</small></label>:<label>{t("Email address","البريد الإلكتروني","Correo electrónico")}<Input type="email" dir="ltr" value={email} maxLength={254} autoComplete="username" required onChange={e=>setEmail(e.target.value)}/></label>}{error&&<p role="alert" className="form-error">{error}</p>}<Button variant="primary" type="submit" disabled={busy}>{anew?t("Save password","حفظ كلمة المرور","Guardar contraseña"):t("Send link","إرسال الرابط","Enviar enlace")}</Button></form></>}
  <p className="account-turn"><Link href="/sign-in">{t("Back to sign in","العودة لتسجيل الدخول","Volver a iniciar sesión")}</Link></p>
 </div></div>;
}
type Me={user:{name:string;email:string;known:boolean;admin:boolean;createdAt:string;image:string|null};ways:string[];keys:{id:string;name:string;createdAt:string;lastUsed:string|null}[];pictures:boolean;copy:string|null};
export function AccountPage(){
 const {t,lang}=useSite(),router=useRouter(),[me,setMe]=useState<Me|null>(null),[error,setError]=useState(""),[leaving,setLeaving]=useState(false),[typed,setTyped]=useState(""),[busy,setBusy]=useState(false);
 const failed=()=>setError(t("That didn't work. Try again.","لم ينجح ذلك. حاول مرة أخرى.","No funcionó. Inténtalo de nuevo."));
 const load=()=>call<Me>("/api/v1/account").then(setMe,(e:Failure)=>{if(e.status===401)router.replace(localPath("/sign-in",lang)+"?next=/account");else failed()});
 useEffect(()=>{void load();/* once */ // eslint-disable-next-line react-hooks/exhaustive-deps
 },[]);
 async function act(what:()=>Promise<unknown>){setBusy(true);setError("");try{await what()}catch{failed()}finally{setBusy(false)}}
 if(!me)return <div className="page account-page"><div className="account-card">{error?<><p role="alert">{error}</p><Button onClick={()=>{setError("");void load()}}>{t("Try again","حاول مرة أخرى","Reintentar")}</Button></>:<Skeleton label={t("Loading…","جاري التحميل…","Cargando…")}/>}</div></div>;
 const day=(d:string)=>new Date(d).toLocaleDateString(lang,{dateStyle:"medium"});
 return <div className="page account-page account-wide">
  <header className="account-head">{me.user.image?<img src={me.user.image} alt="" width={72} height={72}/>:<span aria-hidden="true">{me.user.name.trim().slice(0,1).toUpperCase()}</span>}<div><h1>{me.user.name}</h1><p><bdi dir="ltr">{me.user.email}</bdi></p></div><Button onClick={()=>void act(async()=>{await call("/api/auth/sign-out","POST",{});location.assign(localPath("/",lang))})} disabled={busy}><LogOut size={17}/>{t("Sign out","تسجيل الخروج","Cerrar sesión")}</Button></header>
  {error&&<p role="alert" className="form-error">{error}</p>}
  {(me.user.admin||me.pictures)&&<div className="account-links">{me.user.admin&&<Link href="/admin" className="button secondary">{t("Administration","الإدارة","Administración")}</Link>}{me.pictures&&<PictureButton to="/api/v1/account/picture" label={t("Change picture","غيّر الصورة","Cambiar imagen")} onDone={()=>void load()}/>}</div>}
  <section className="account-card"><h2><Settings2 size={19}/>{t("Your settings","إعداداتك","Tus ajustes")}</h2><p>{me.copy?t("Theme, settings, bookmarks and homepage are kept here. Saved on","الثيم والإعدادات والإشارات والصفحة الرئيسية محفوظة هنا. آخر حفظ","El tema, los ajustes, los marcadores y la página de inicio están guardados aquí. Guardado el")+" "+day(me.copy)+".":t("Connect Dust to keep your theme, settings and bookmarks here, also when you change computers.","اربط Dust لتبقى سمتك وإعداداتك وإشاراتك هنا حتى لو غيّرت الجهاز.","Conecta Dust para guardar aquí tu tema, tus ajustes y tus marcadores, aunque cambies de equipo.")}</p>{me.copy&&<Button disabled={busy} onClick={()=>void act(async()=>{await call("/api/v1/account/settings","DELETE",{});await load()})}>{t("Delete this copy","احذف هذه النسخة","Eliminar esta copia")}</Button>}</section>
  <section className="account-card"><h2><Monitor size={19}/>{t("Your Dust","Dust لديك","Tu Dust")}</h2>{me.keys.length>0?<ul className="account-keys">{me.keys.map(k=><li key={k.id}><div><b>{t("Connected","مرتبط","Conectado")} {day(k.createdAt)}</b><small>{k.lastUsed?t("Last used","آخر استخدام","Último uso")+" "+day(k.lastUsed):t("Not used yet","لم يُستخدم بعد","Sin usar")}</small></div><Button disabled={busy} aria-label={t("Disconnect","إلغاء الربط","Desconectar")} onClick={()=>void act(async()=>{await call("/api/v1/account/keys","DELETE",{id:k.id});await load()})}><Trash2 size={16}/></Button></li>)}</ul>:<p>{t("In Dust, open Settings, then Account, and press Connect. The rest happens by itself.","في Dust افتح الإعدادات ثم الحساب واضغط «ربط»، والباقي يتم وحده.","En Dust, abre Ajustes, luego Cuenta, y pulsa Conectar. Lo demás se hace solo.")}</p>}</section>
  {!me.user.admin&&<section className="account-leave"><Button variant="ghost" onClick={()=>{setTyped("");setLeaving(true)}}>{t("Delete account","حذف الحساب","Eliminar cuenta")}</Button></section>}
  <Dialog open={leaving} onClose={()=>setLeaving(false)} title={t("Delete this account?","حذف هذا الحساب؟","¿Eliminar esta cuenta?")} closeLabel={t("Close","إغلاق","Cerrar")}><form className="account-form" onSubmit={e=>{e.preventDefault();void act(async()=>{await call("/api/v1/account","DELETE",{email:typed});location.assign(localPath("/",lang))})}}><p>{t("It goes with its settings and picture, and can't be brought back. Type your email address to confirm.","سيُحذف مع إعداداته وصورته ولا يمكن استعادته. اكتب بريدك للتأكيد.","Se elimina con sus ajustes e imagen y no se puede recuperar. Escribe tu correo para confirmar.")}</p><Input type="email" dir="ltr" value={typed} required aria-label={t("Email address","البريد الإلكتروني","Correo electrónico")} placeholder={me.user.email} onChange={e=>setTyped(e.target.value)}/><Button variant="primary" type="submit" disabled={busy||typed.trim().toLowerCase()!==me.user.email.toLowerCase()}>{t("Delete account","حذف الحساب","Eliminar cuenta")}</Button></form></Dialog>
 </div>;
}
