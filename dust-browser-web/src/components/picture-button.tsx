"use client";
import {useRef,useState} from "react";
import {ImageUp} from "lucide-react";
import {Button,Input} from "./ui";
import {useSite} from "./site-context";
/** Chooses a picture and sends it to this website, which checks it and keeps it. */
export function PictureButton({to,label,onDone}:{to:string;label:string;onDone:(image:string|null)=>void}){
 const {t}=useSite(),file=useRef<HTMLInputElement>(null),[busy,setBusy]=useState(false),[error,setError]=useState("");
 async function send(picture:File){
  if(picture.size>4_000_000){setError(t("Choose a picture smaller than 4 MB.","اختر صورة أصغر من 4 ميجابايت.","Elige una imagen de menos de 4 MB."));return}
  setBusy(true);setError("");
  try{
   const r=await fetch(to,{method:"POST",credentials:"same-origin",headers:{"Content-Type":"application/octet-stream"},body:picture}),data=await r.json().catch(()=>null);
   if(r.ok)onDone(data.image);
   else setError(data?.error?.code==="NOT_A_PICTURE"?t("Use a JPEG, PNG or WebP picture.","استخدم صورة JPEG أو PNG أو WebP.","Usa una imagen JPEG, PNG o WebP."):data?.error?.code==="PICTURES_NOT_CONFIGURED"?t("Pictures can't be uploaded yet.","رفع الصور غير متاح بعد.","Todavía no se pueden subir imágenes."):t("The picture wasn't uploaded. Try again.","لم تُرفع الصورة. حاول مرة أخرى.","No se subió la imagen. Inténtalo de nuevo."));
  }catch{setError(t("The picture wasn't uploaded. Try again.","لم تُرفع الصورة. حاول مرة أخرى.","No se subió la imagen. Inténtalo de nuevo."))}
  finally{setBusy(false);if(file.current)file.current.value=""}
 }
 return <div className="picture-button"><Input ref={file} type="file" accept="image/jpeg,image/png,image/webp" hidden aria-hidden tabIndex={-1} onChange={e=>{const f=e.target.files?.[0];if(f)void send(f)}}/><Button type="button" disabled={busy} onClick={()=>file.current?.click()}><ImageUp size={17}/>{busy?t("Uploading…","جاري الرفع…","Subiendo…"):label}</Button>{error&&<p role="alert" className="form-error">{error}</p>}</div>;
}
