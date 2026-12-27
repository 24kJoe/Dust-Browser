"use client";

import {usePathname} from "next/navigation";
import {useLayoutEffect,useRef,type ReactNode} from "react";

const ease="cubic-bezier(.23,1,.32,1)";
const revealSelector="[data-reveal],.help-section,.help-resources,.help-report-grid,.help-related,.product-feature-detail,.doc-section,.release-card,.roadmap-col,.journal-releases,.journal-related";

/**
 * Animate only after a real route commit or viewport intersection.
 * No scroll hijacking, hidden-by-default content, or navigation delay.
 */
export function SiteMotion({children}:{children:ReactNode}){
  const path=usePathname();
  const main=useRef<HTMLElement>(null);
  const lastPath=useRef<string|null>(null);
  useLayoutEffect(()=>{
    const element=main.current;
    if(!element||typeof element.animate!=="function")return;
    const media=window.matchMedia("(prefers-reduced-motion: reduce)");
    const animations=new Set<Animation>();
    let observer:IntersectionObserver|undefined;
    let mutation:MutationObserver|undefined;
    const seen=new WeakSet<Element>();
    const first=lastPath.current===null;
    lastPath.current=path;
    function play(target:Element,frames:Keyframe[],duration:number,delay=0){
      if(media.matches)return;
      const animation=target.animate(frames,{duration,delay,easing:ease,fill:"backwards"});
      animations.add(animation);
      animation.finished.catch(()=>{}).finally(()=>animations.delete(animation));
    }
    function register(){
      if(!observer||media.matches||!element)return;
      const items=Array.from(element.querySelectorAll<HTMLElement>(revealSelector));
      for(const target of items){
        if(seen.has(target))continue;
        seen.add(target);
        // Avoid animating a parent and its nested children simultaneously.
        if(target.parentElement?.closest(revealSelector))continue;
        const bounds=target.getBoundingClientRect();
        if(bounds.top>=window.innerHeight-25)observer.observe(target);
      }
    }
    function cancel(){observer?.disconnect();mutation?.disconnect();for(const animation of animations)animation.cancel();animations.clear();}
    function changed(){if(media.matches)cancel();else{register();mutation?.observe(element!,{childList:true,subtree:true});}}
    if(!media.matches){
      // The first page arrives by CSS (polish.css), from the first paint on.
      if(!first){
        document.documentElement.dataset.been="true";
        // The header and footer remain stable; native scroll restoration remains untouched.
        play(element,[{opacity:.47,transform:"translateY(5px)"},{opacity:1,transform:"translateY(0)"}],240);
      }
      if("IntersectionObserver" in window){
        observer=new IntersectionObserver(entries=>{
          // What comes into view together follows one another, a little apart.
          entries.filter(entry=>entry.isIntersecting).forEach((entry,index)=>{
            observer?.unobserve(entry.target);
            play(entry.target,[{opacity:0,transform:"translateY(16px)"},{opacity:1,transform:"translateY(0)"}],480,Math.min(index,4)*50);
          });
        },{rootMargin:"0px 0px -8% 0px",threshold:.04});
        register();
        // Dynamic help search/release results may arrive after mounting.
        mutation=new MutationObserver(records=>{
          if(records.some(record=>Array.from(record.addedNodes).some(node=>node.nodeType===Node.ELEMENT_NODE)))register();
        });
        mutation.observe(element,{childList:true,subtree:true});
      }
    }
    media.addEventListener("change",changed);
    return()=>{media.removeEventListener("change",changed);cancel();};
  },[path]);
  return <main ref={main} id="main">{children}</main>;
}
