import type {Language} from "./browser-data";
/** Every language has its own addresses: English at /help, Arabic at /ar/help, Spanish at /es/help. */
export const languages=["en","ar","es"] as const satisfies readonly Language[];
export const languageIndex:Record<Language,0|1|2>={en:0,ar:1,es:2};
/** The language that an address belongs to, and the address without it. */
export function readPath(path:string):{lang:Language;path:string}{
 const found=/^\/(ar|es)(?=\/|$)/.exec(path);
 const bare=(found?path.slice(found[0].length):path).replace(/(.)\/+$/,"$1")||"/";
 return {lang:(found?.[1] as Language)??"en",path:bare};
}
export const barePath=(path:string)=>readPath(path).path;
/** Leaves alone what is the same in every language: other sites, files, the API and the administration. */
export function localPath(href:string,lang:Language){
 if(lang==="en"||!href.startsWith("/")||href.startsWith("//")||/^\/(ar|es|api|admin|downloads|fonts|shots|share)(?=[/?#]|$)/.test(href))return href;
 return "/"+lang+(/^\/(?=[?#]|$)/.test(href)?href.slice(1):href);
}
