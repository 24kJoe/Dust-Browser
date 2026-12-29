"use client";
import {useEffect,useState} from "react";
import Link from "./site-context";
import {useSite} from "./site";
import type {Post} from "@/lib/blog-content";
import type {CmsPost,CmsRelease} from "@/lib/cms";
export type PublicPost=Omit<CmsPost,"revision"|"status"|"updatedAt">;
export type PublicRelease=Omit<CmsRelease,"revision"|"status"|"updatedAt">;
export function toPost(p:PublicPost):Post{return {id:p.slug,category:p.category,image:p.image,title:p.title,description:p.description,paragraphs:p.paragraphs,date:p.publishedAt}}
export function useEditorialReleases(){
 const [items,setItems]=useState<PublicRelease[]>([]);
 useEffect(()=>{const controller=new AbortController();fetch("/api/v1/content/releases",{signal:controller.signal}).then(r=>r.ok?r.json():null).then(r=>{if(r)setItems(r.releases)}).catch(()=>{});return()=>controller.abort()},[]);
 return items;
}
export function EditorialReleaseNotes({filter="all",query=""}:{filter?:string;query?:string}){
 const {t,lang}=useSite();const entries=useEditorialReleases().filter(r=>(filter==="all"||r.channel===filter)&&[r.version,t(...r.title),t(...r.notes)].join(" ").toLowerCase().includes(query.toLowerCase()));
 if(!entries.length)return null;
 return <section className="editorial-release-section"><div className="modern-more-heading"><h2>{t("From the Dust team","من فريق Dust","Del equipo de Dust")}</h2><Link href="/updates" className="product-text-link">{t("Check signed updates","تحقق من التحديثات الموقعة","Comprobar actualizaciones firmadas")}</Link></div><p className="admin-muted">{t("Release announcements and change notes. Installer availability is verified separately.","أخبار الإصدارات وملاحظات التغييرات. التحقق من توفر المثبتات يتم بشكل مستقل.","Anuncios de versiones y notas de cambios. La disponibilidad de instaladores se verifica por separado.")}</p>{entries.map(r=><article className="release-card" key={r.id}><h2>{t(...r.title)}</h2><div className="release-meta"><span className="status-label">{r.channel}</span><span dir="ltr">{r.version}</span>{r.publishedAt&&<span>{new Date(r.publishedAt).toLocaleDateString(lang)}</span>}</div><p style={{whiteSpace:"pre-wrap",overflowWrap:"anywhere"}}>{t(...r.notes)}</p></article>)}</section>
}
