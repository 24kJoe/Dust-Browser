"use client";
import {useId,useRef,useState,useEffect,useLayoutEffect,type CSSProperties,type ReactNode,type KeyboardEvent,type ComponentPropsWithRef} from "react";
import {createPortal} from "react-dom";
import {Check,ChevronDown,Search,X} from "lucide-react";

type Choice={value:string;label:string;description?:string;disabled?:boolean};
export function Button({className="",variant="secondary",...props}:ComponentPropsWithRef<"button">&{variant?:"primary"|"secondary"|"icon"|"ghost"}) {
 return <button type="button" className={` ${variant==="icon"?"icon-btn":variant==="ghost"?"ui-ghost":"button "+variant} ${className}`} {...props}/>;
}
export function Input({className="",...props}:ComponentPropsWithRef<"input">){return <input className={`ui-input ${className}`} {...props}/>}
export function Textarea({className="",...props}:ComponentPropsWithRef<"textarea">){return <textarea className={`ui-input ui-textarea ${className}`} {...props}/>}
export function SearchField({value,onChange,label,placeholder=label,clearLabel="Clear",className=""}:{value:string;onChange:(v:string)=>void;label:string;placeholder?:string;clearLabel?:string;className?:string}){
 return <div className={"ui-search "+className}><Search size={18} aria-hidden/><Input value={value} aria-label={label} placeholder={placeholder} onChange={e=>onChange(e.target.value)}/>{value&&<Button variant="icon" aria-label={clearLabel} onClick={()=>onChange("")}><X size={16}/></Button>}</div>
}
export function Select({options,value,onChange,label,placeholder=label,compact=false,disabled=false}:{options:Choice[];value:string;onChange:(v:string)=>void;label:string;placeholder?:string;compact?:boolean;disabled?:boolean}){
 const id=useId(),button=useRef<HTMLButtonElement>(null),list=useRef<HTMLDivElement>(null),keys=useRef({text:"",at:0});
 const [open,setOpen]=useState(false),[active,setActive]=useState(-1),[position,setPosition]=useState<CSSProperties>();
 const selected=options.find(o=>o.value===value),selectedIndex=options.findIndex(o=>o.value===value);
 const available=options.map((o,i)=>o.disabled?-1:i).filter(i=>i>=0);
 function close(){setOpen(false);setPosition(undefined);}
 function show(index=selectedIndex){setActive(available.includes(index)?index:available[0]??-1);setOpen(true);}
 function choose(i:number){if(i>=0&&!options[i]?.disabled){onChange(options[i].value);close();button.current?.focus()}}
 function keydown(e:KeyboardEvent<HTMLButtonElement>){
  if(["ArrowDown","ArrowUp","Home","End","Enter"," "].includes(e.key)){e.preventDefault();if(!open){show(e.key==="Home"?available[0]:e.key==="End"?available.at(-1):selectedIndex);return}if(e.key==="Enter"||e.key===" "){choose(active);return}const at=available.indexOf(active);setActive(e.key==="Home"?available[0]??-1:e.key==="End"?available.at(-1)??-1:available[Math.max(0,Math.min(available.length-1,at+(e.key==="ArrowDown"?1:-1)))]??-1);return}
  if(e.key==="Escape"&&open){e.preventDefault();close();return}if(e.key==="Tab"){close();return}
  if(e.key.length===1&&!e.altKey&&!e.ctrlKey&&!e.metaKey){e.preventDefault();const now=Date.now();keys.current={text:(now-keys.current.at<650?keys.current.text:"")+e.key.toLocaleLowerCase(),at:now};const query=keys.current.text;const match=available.find(i=>options[i].label.toLocaleLowerCase().startsWith(query));if(match!==undefined){if(open)setActive(match);else show(match)}}
 }
 useLayoutEffect(()=>{if(!open)return;function measure(){const x=button.current?.getBoundingClientRect();if(!x)return;const below=window.innerHeight-x.bottom-12,above=x.top-12,up=below<220&&above>below;const width=Math.min(Math.max(x.width,compact?168:0),window.innerWidth-24);const rtl=document.documentElement.dir==="rtl";setPosition({left:Math.max(12,Math.min(window.innerWidth-width-12,rtl?x.right-width:x.left)),width,maxHeight:Math.max(80,Math.min(300,up?above:below)),[up?"bottom":"top"]:up?window.innerHeight-x.top+6:x.bottom+6,transformOrigin:up?"bottom":"top"});}
 measure();window.addEventListener("resize",measure);window.addEventListener("scroll",measure,true);return()=>{window.removeEventListener("resize",measure);window.removeEventListener("scroll",measure,true)}},[open,compact]);
 useEffect(()=>{if(!open)return;function outside(e:PointerEvent){if(!button.current?.contains(e.target as Node)&&!list.current?.contains(e.target as Node))close()}document.addEventListener("pointerdown",outside);return()=>document.removeEventListener("pointerdown",outside)},[open]);
 useLayoutEffect(()=>{if(open&&position)list.current?.querySelector('[data-active="true"]')?.scrollIntoView({block:"nearest"});},[active,open,position]);
 return <div className={"ui-select "+(compact?"compact":"")}><button ref={button} type="button" className="ui-select-trigger" role="combobox" aria-label={label} aria-expanded={open} aria-haspopup="listbox" aria-controls={open?id:undefined} aria-activedescendant={open&&active>=0?id+"-"+active:undefined} disabled={disabled} onClick={()=>open?close():show()} onKeyDown={keydown}><span>{selected?.label||placeholder}</span><ChevronDown className={open?"turned":""} size={17} aria-hidden/></button>{open&&position&&createPortal(<div className="ui-options" ref={list} id={id} role="listbox" aria-label={label} style={position}>{options.map((o,i)=><div key={o.value} id={id+"-"+i} role="option" aria-selected={value===o.value} aria-disabled={!!o.disabled} data-active={i===active} className="ui-option" onMouseMove={()=>!o.disabled&&setActive(i)} onPointerDown={e=>e.preventDefault()} onClick={()=>!o.disabled&&choose(i)}><span>{o.label}{o.description&&<small>{o.description}</small>}</span>{value===o.value&&<Check size={16}/>}</div>)}</div>,document.body)}</div>
}
export function Accordion({items}:{items:{id:string;title:string;body:ReactNode}[]}){
 const id=useId();const [active,setActive]=useState<string|null>(null);
 return <div className="ui-accordion">{items.map((item,i)=><div className="ui-accordion-item" key={item.id}><h3><button type="button" id={id+"-button-"+i} aria-controls={id+"-panel-"+i} aria-expanded={active===item.id} onClick={()=>setActive(active===item.id?null:item.id)}>{item.title}<ChevronDown size={19} className={active===item.id?"turned":""}/></button></h3><div id={id+"-panel-"+i} role="region" aria-labelledby={id+"-button-"+i} aria-hidden={active!==item.id} inert={active!==item.id} className="ui-accordion-panel" data-open={active===item.id}><div>{item.body}</div></div></div>)}</div>
}
export function Dialog({open,onClose,title,closeLabel="Close",children}:{open:boolean;onClose:()=>void;title:string;closeLabel?:string;children:ReactNode}){
 const ref=useRef<HTMLDialogElement>(null),id=useId();
 useEffect(()=>{const dialog=ref.current;if(!dialog)return;if(open&&!dialog.open)dialog.showModal();if(!open&&dialog.open)dialog.close();},[open]);
 return <dialog ref={ref} className="ui-dialog" aria-labelledby={id} onCancel={e=>{e.preventDefault();onClose()}} onClick={e=>{if(e.target===ref.current)onClose()}}><div className="ui-dialog-inner"><div className="ui-dialog-heading"><h2 id={id}>{title}</h2><Button variant="icon" onClick={onClose} aria-label={closeLabel}><X size={20}/></Button></div>{children}</div></dialog>
}
