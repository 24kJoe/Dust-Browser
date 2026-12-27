"use client";
import NextLink from "next/link";
import {createContext,useContext,type ComponentProps} from "react";
import type {Language} from "@/lib/browser-data";
import {localPath} from "@/lib/locale";
export const Context=createContext<{lang:Language;t:(en:string,ar:string,es?:string)=>string;setLang:(lang:Language)=>void;dark:boolean;toggleTheme:()=>void}>({lang:"en",t:en=>en,setLang:()=>{},dark:false,toggleTheme:()=>{}});
export const useSite=()=>useContext(Context);
/** A link that stays in the language of the page. */
export default function Link({href,...rest}:ComponentProps<typeof NextLink>){const {lang}=useSite();return <NextLink href={typeof href==="string"?localPath(href,lang):href} {...rest}/>}
