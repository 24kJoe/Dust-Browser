import type {MetadataRoute} from "next";
import {siteName} from "@/lib/seo";
export const dynamic="force-static";
export default function manifest():MetadataRoute.Manifest{return {name:siteName,short_name:"Dust",start_url:"/",display:"browser",background_color:"#f8f7f4",theme_color:"#1b1b1d",icons:[{src:"/icon-192.png?v=4",sizes:"192x192",type:"image/png"},{src:"/icon-512.png?v=4",sizes:"512x512",type:"image/png"}]}}
