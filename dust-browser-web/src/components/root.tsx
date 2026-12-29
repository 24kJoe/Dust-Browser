import type {ReactNode} from "react";
import type {Language} from "@/lib/browser-data";
import {PublicFooter,PublicHeader,SiteProvider,SkipLink} from "@/components/site";
import {SiteMotion} from "@/components/site-motion";
import "@/app/globals.css";

import "@/app/product.css";
import "@/app/modern.css";
import "@/app/ui.css";
import "@/app/layout-adaptive.css";
import "@/app/admin.css";
import "@/app/news.css";
import "@/app/home.css";
import "@/app/polish.css";
import "@/app/fresh.css";
import "@/app/help.css";
import "@/app/account.css";
const theme=`document.documentElement.dataset.theme=localStorage.getItem("dust-theme")||(matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light")`;
/** English has the plain addresses, so people who chose another language, or whose browser speaks it, go on to theirs. */
const onward=`const known=["ar","en","es"],asked=new URLSearchParams(location.search).get("lang");let lang=localStorage.getItem("dust-lang");if(!known.includes(lang)&&known.includes(asked)){lang=asked;localStorage.setItem("dust-lang",asked)}if(!known.includes(lang))lang=(navigator.languages||[]).map(x=>x.split("-")[0]).find(x=>known.includes(x))||"en";if(lang!=="en")location.replace("/"+lang+(location.pathname==="/"?"":location.pathname)+location.search+location.hash)`;
const own=`const lang=localStorage.getItem("dust-lang");if(["ar","es"].includes(lang)){document.documentElement.lang=lang;document.documentElement.dir=lang==="ar"?"rtl":"ltr"}`;
/** The whole document. Without `lang` the page is the same address in every language, like the administration. */
export function Root({lang,children}:{lang?:Language;children:ReactNode}){
 const letters=lang==="ar"?"arabic":"manrope";
 return <html lang={lang??"en"} dir={lang==="ar"?"rtl":"ltr"} suppressHydrationWarning><head>
  <meta name="theme-color" media="(prefers-color-scheme: light)" content="#f8f7f4"/><meta name="theme-color" media="(prefers-color-scheme: dark)" content="#111318"/>
  {["regular","bold"].map(w=><link key={w} rel="preload" as="font" type="font/ttf" crossOrigin="anonymous" href={`/fonts/${letters}-${w}.ttf`}/>)}
  <script dangerouslySetInnerHTML={{__html:`try{${theme};${lang==="en"?onward:lang?"":own}}catch{}`}}/>
 </head><body><SiteProvider lang={lang}><SkipLink/><PublicHeader/><SiteMotion>{children}</SiteMotion><PublicFooter/></SiteProvider></body></html>
}
