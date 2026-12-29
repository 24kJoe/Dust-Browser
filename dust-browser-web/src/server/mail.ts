import type {Environment} from "./db/client";
type Lang="en"|"ar"|"es";
const sender=(env:Environment)=>{const key=String(env.RESEND_API_KEY??"").trim(),from=String(env.EMAIL_FROM??"").trim();return key&&/^[^\r\n]*[^\s@<]+@[^\s@>]+>?$/.test(from)?{key,from}:null};
/** Whether this website can send mail. Without it nobody is offered a way that leads nowhere. */
export const canMail=(env:Environment)=>!!sender(env);
const words={
 en:{subject:"Choose a new password for Dust",hello:"Somebody asked for a new password for your Dust account. If it was you, press the button.",press:"Choose a new password",ends:"The link works once, for one hour. If it wasn't you, there is nothing to do: your password stays as it is."},
 ar:{subject:"اختر كلمة مرور جديدة لـ Dust",hello:"طلب أحدهم كلمة مرور جديدة لحسابك في Dust. إن كنت أنت فاضغط الزر.",press:"اختيار كلمة مرور جديدة",ends:"يعمل الرابط مرة واحدة ولمدة ساعة. إن لم تكن أنت فلا داعي لفعل شيء، وتبقى كلمة مرورك كما هي."},
 es:{subject:"Elige una nueva contraseña para Dust",hello:"Alguien pidió una nueva contraseña para tu cuenta de Dust. Si fuiste tú, pulsa el botón.",press:"Elegir una nueva contraseña",ends:"El enlace funciona una vez, durante una hora. Si no fuiste tú, no tienes que hacer nada: tu contraseña sigue igual."},
};
/** The token stands behind the #, so it never reaches a server or its records when the link is opened. */
export const resetLink=(origin:string,lang:Lang,token:string)=>`${origin}${lang==="en"?"":"/"+lang}/reset-password#${encodeURIComponent(token)}`;
export function resetLetter(link:string,lang:Lang){
 const t=words[lang],dir=lang==="ar"?"rtl":"ltr";
 return {subject:t.subject,text:`${t.hello}\n\n${link}\n\n${t.ends}`,
  html:`<!doctype html><html lang="${lang}" dir="${dir}"><body style="margin:0;padding:32px 16px;background:#f3f4f5;font-family:Segoe UI,Arial,sans-serif;color:#141516"><div style="max-width:460px;margin:auto;padding:32px;background:#fff;border-radius:18px;text-align:start"><h1 style="margin:0 0 16px;font-size:22px">Dust</h1><p style="font-size:16px;line-height:1.6">${t.hello}</p><p style="margin:28px 0"><a href="${link}" style="display:inline-block;padding:13px 24px;border-radius:24px;background:#141516;color:#fff;text-decoration:none;font-weight:600">${t.press}</a></p><p style="font-size:13px;line-height:1.6;color:#666a70">${t.ends}</p></div></body></html>`};
}
/** Sends through Resend. What goes wrong is told without the address or the letter. */
export async function sendMail(env:Environment,to:string,letter:{subject:string;text:string;html:string},fetcher:typeof fetch=fetch){
 const s=sender(env);if(!s)throw new Error("Mail not configured");
 const r=await fetcher("https://api.resend.com/emails",{method:"POST",headers:{Authorization:"Bearer "+s.key,"Content-Type":"application/json"},body:JSON.stringify({from:s.from,to:[to],...letter}),signal:AbortSignal.timeout(10_000)});
 await r.body?.cancel();
 if(!r.ok)throw new Error("Mail refused: "+r.status);
}
