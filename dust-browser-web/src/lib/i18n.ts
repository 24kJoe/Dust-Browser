import type {Language} from "./browser-data";
import native from "./native-es.json";
import site from "./site-es.json";
const esWords:Record<string,string>={...native,...site};
export function translate(lang:Language,en:string,ar:string,es?:string){return lang==="ar"?ar:lang==="es"?es??esWords[en]??en:en}
export function spanish(en:string){return esWords[en]??en}
