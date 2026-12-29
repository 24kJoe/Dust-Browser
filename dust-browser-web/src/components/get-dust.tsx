"use client";
import {useEffect,useState} from "react";
import {ArrowDownToLine} from "lucide-react";
import Link from "./site-context";
import {useSite} from "./site";
import {WindowsMark} from "./dust-preview";
import {detectDevice} from "@/lib/browser-data";
import {macRelease} from "@/lib/mac-release";

/** Whether this visitor sits at a Mac and there is something for it. Until that is known, the page speaks of Windows. */
export function useMac(){
 const [mac,setMac]=useState(false);
 useEffect(()=>{if(!macRelease)return;let live=true;detectDevice().then(d=>{if(live)setMac(d.platform==="macos")});return()=>{live=false}},[]);
 return mac;
}
/** The big button that leads to the download, and starts it. */
export function GetDust(){
 const {t}=useSite(),mac=useMac();
 return <Link href="/download?start=1" className="product-download-button">{mac?<ArrowDownToLine size={18}/>:<WindowsMark size={18}/>}{mac?t("Download for Mac","حمّل لماك","Descargar para Mac"):t("Download for Windows","حمّل لويندوز","Descargar para Windows")}</Link>;
}
