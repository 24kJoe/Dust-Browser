import glyphs from "@/lib/native-icons.json";
import type {SVGProps} from "react";

export type DustGlyph=keyof typeof glyphs;
export function DustIcon({name,size=24,className="",...props}:{name:DustGlyph;size?:number;className?:string}&Omit<SVGProps<SVGSVGElement>,"name">){
 return <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={`dust-icon dust-glyph-${name} ${className}`} {...props}>
  {glyphs[name].map((shape,i)=>{
   const filled=shape.startsWith("fill "),def=filled?shape.slice(5):shape;
   const [kind,...parts]=def.split(" "),v=parts.map(Number);
   const common={fill:filled?"currentColor":"none",stroke:filled?"none":"currentColor"};
   if(kind==="c")return <circle key={i} {...common} cx={v[0]} cy={v[1]} r={v[2]}/>;
   if(kind==="r")return <rect key={i} {...common} x={v[0]} y={v[1]} width={v[2]} height={v[3]} rx={v[4]}/>;
   return <path key={i} {...common} d={def}/>;
  })}
 </svg>
}

export function FeatureIcon({name,size=24}:{name:string;size?:number}){
 const icons:Record<string,DustGlyph>={layers:"people",home:"home",shield:"shield",split:"panel",focus:"focus",time:"history",chart:"history",key:"key",puzzle:"extension"};
 return <DustIcon name={icons[name]??"globe"} size={size}/>;
}
