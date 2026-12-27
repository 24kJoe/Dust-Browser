"use client";
import {useEffect,useRef} from "react";

type Grain={x:number;y:number;tx:number;ty:number;vx:number;vy:number;size:number;wait:number;tone:number;loose:boolean};
/**
 * Dust that gathers into a word. Grains come in on a curve, settle, and give way to the pointer.
 * It draws nothing while it is out of sight or at rest, and a still picture when less motion is wanted.
 */
export function DustType({text}:{text:string}){
 const canvas=useRef<HTMLCanvasElement>(null);
 useEffect(()=>{
  const node=canvas.current,pen=node?.getContext("2d");
  if(!node||!pen)return;
  const still=window.matchMedia("(prefers-reduced-motion: reduce)");
  let grains:Grain[]=[],width=0,height=0,frame=0,start=0,visible=true,live=true,pointer:{x:number;y:number}|null=null,colors:string[]=[];
  function palette(){const s=getComputedStyle(document.documentElement);colors=[s.getPropertyValue("--ink"),s.getPropertyValue("--accent"),"#c79a4b"]}
  function build(){
   const box=node!.getBoundingClientRect(),ratio=Math.min(devicePixelRatio||1,2);
   if(!box.width||!box.height)return;
   width=box.width;height=box.height;node!.width=width*ratio;node!.height=height*ratio;pen!.setTransform(ratio,0,0,ratio,0,0);
   const plan=document.createElement("canvas"),p=plan.getContext("2d",{willReadFrequently:true});if(!p)return;
   plan.width=Math.round(width);plan.height=Math.round(height);
   let size=height*.86;p.font=`700 ${size}px Manrope, Arial, sans-serif`;
   const wide=p.measureText(text).width;if(wide>width*.92)size*=width*.92/wide;
   p.font=`700 ${size}px Manrope, Arial, sans-serif`;p.textAlign="center";p.textBaseline="middle";p.fillText(text,width/2,height/2+size*.04);
   const dots=p.getImageData(0,0,plan.width,plan.height).data,step=Math.max(3,Math.round(Math.sqrt(width*height)/170));
   grains=[];
   for(let y=0;y<plan.height;y+=step)for(let x=0;x<plan.width;x+=step){
    if(dots[(y*plan.width+x)*4+3]<130)continue;
    const angle=Math.random()*Math.PI*2,far=Math.max(width,height)*(.35+Math.random()*.5);
    grains.push({tx:x+(Math.random()-.5)*step*.7,ty:y+(Math.random()-.5)*step*.7,x:width/2+Math.cos(angle)*far,y:height/2+Math.sin(angle)*far*.6,vx:-Math.sin(angle)*5,vy:Math.cos(angle)*4,size:step*(.26+Math.random()*.3),wait:x/plan.width*420+Math.random()*260,tone:Math.random()<.2?1:Math.random()<.07?2:0,loose:false});
   }
   // A few never settle, as dust does.
   for(let i=0;i<46;i++)grains.push({tx:0,ty:0,x:Math.random()*width,y:Math.random()*height,vx:.06+Math.random()*.16,vy:-.03-Math.random()*.08,size:.7+Math.random()*1.7,wait:0,tone:2,loose:true});
   palette();start=performance.now();
   if(still.matches){for(const g of grains){if(!g.loose){g.x=g.tx;g.y=g.ty}}draw(1);}else wake();
  }
  function draw(fade:number){
   pen!.clearRect(0,0,width,height);
   colors.forEach((color,tone)=>{pen!.fillStyle=color;pen!.globalAlpha=(tone===2?.7:1)*fade;pen!.beginPath();for(const g of grains){if(g.tone!==tone)continue;pen!.moveTo(g.x+g.size,g.y);pen!.arc(g.x,g.y,g.size,0,7)}pen!.fill()});
   pen!.globalAlpha=1;
  }
  let last=0;
  function tick(now:number){
   frame=0;if(!live||!visible||still.matches)return;
   const age=now-start,beat=Math.min(2.5,last?(now-last)/16.7:1);last=now;
   for(const g of grains){
    if(g.loose){g.x+=g.vx*beat;g.y+=g.vy*beat;if(g.x>width+4)g.x=-4;if(g.y<-4)g.y=height+4;continue}
    if(age<g.wait){g.x+=g.vx*.3*beat;g.y+=g.vy*.3*beat;continue}
    let ax=(g.tx-g.x)*.022,ay=(g.ty-g.y)*.022;
    if(pointer){const dx=g.x-pointer.x,dy=g.y-pointer.y,near=dx*dx+dy*dy;if(near<5200){const push=(1-near/5200)*2.1/Math.max(8,Math.sqrt(near));ax+=dx*push;ay+=dy*push}}
    g.vx=(g.vx+ax*beat)*Math.pow(.86,beat);g.vy=(g.vy+ay*beat)*Math.pow(.86,beat);g.x+=g.vx*beat;g.y+=g.vy*beat;
   }
   draw(Math.min(1,age/500));wake();
  }
  function wake(){if(!frame&&live&&visible&&!still.matches)frame=requestAnimationFrame(tick)}
  const move=(e:PointerEvent)=>{const box=node.getBoundingClientRect();pointer={x:e.clientX-box.left,y:e.clientY-box.top};wake()},leave=()=>{pointer=null};
  const seen=new IntersectionObserver(([entry])=>{visible=entry.isIntersecting;last=0;wake()}),theme=new MutationObserver(()=>{palette();if(still.matches)draw(1)});
  let before=0;const resized=new ResizeObserver(([entry])=>{const now=Math.round(entry.contentRect.width);if(now!==before){before=now;build()}});
  let cancelled=false;
  document.fonts.load("700 80px Manrope").catch(()=>{}).then(()=>{if(cancelled)return;resized.observe(node)});
  seen.observe(node);theme.observe(document.documentElement,{attributes:true,attributeFilter:["data-theme"]});
  node.addEventListener("pointermove",move);node.addEventListener("pointerleave",leave);still.addEventListener("change",build);
  return()=>{cancelled=true;live=false;cancelAnimationFrame(frame);resized.disconnect();seen.disconnect();theme.disconnect();node.removeEventListener("pointermove",move);node.removeEventListener("pointerleave",leave);still.removeEventListener("change",build)};
 },[text]);
 return <canvas ref={canvas} className="news-dust" aria-hidden="true"/>;
}
