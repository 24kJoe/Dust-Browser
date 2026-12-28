// The pictures that a link to the website shows in chats and social networks (public/share), and the icons.
// Run it after changing a title in src/lib/seo.ts:  node --import tsx scripts/share-pictures.mjs
import {spawn} from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {pathToFileURL} from "node:url";
import sharp from "sharp";
import {sharePictures} from "../src/lib/seo.ts";
// The icon is that of the browser itself.
const root=path.resolve(import.meta.dirname,"../.."),svg=fs.readFileSync(path.join(root,"design/logo/dust.svg"),"utf8");
const pub=path.resolve(import.meta.dirname,"../public"),out=path.join(pub,"share"),file=p=>pathToFileURL(path.join(pub,p)).href;
fs.writeFileSync(path.join(pub,"icon.svg"),svg);
const edge=["C:/Program Files/Google/Chrome/Application/chrome.exe","C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe","C:/Program Files/Microsoft/Edge/Application/msedge.exe"].find(p=>fs.existsSync(p));
if(!edge)throw Error("Chrome is needed to draw the pictures.");
const colors={dust:["#dfe5fa","#f1dff2"],"dust-dark":["#2a3046","#3a2c40"],aurora:["#c4e9e1","#d5ddf5"],dunes:["#f3ddd0","#f4e7cd"],ocean:["#c9def4","#c6e8ec"],rose:["#f5d5df","#f3dfcf"],forest:["#cfe0d7","#e2e8cf"],settings:["#dfe5fa","#f1dff2"]};
const esc=s=>s.replace(/[&<>]/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;"})[c]);
// An article shows the page of Dust that it is about, whole and in its own language.
const page=({title,shot,page:own,lang})=>{const [one,two]=colors[shot],rtl=lang==="ar",dark=shot==="dust-dark";return `<!doctype html><html lang="${lang}" dir="${rtl?"rtl":"ltr"}"><meta charset="utf-8"><style>
@font-face{font-family:M;src:url(${file("fonts/manrope-bold.ttf")})}@font-face{font-family:A;src:url(${file("fonts/arabic-bold.ttf")})}
*{box-sizing:border-box;margin:0}body{width:1200px;height:630px;overflow:hidden;position:relative;background:linear-gradient(105deg,${one},${two});font-family:${rtl?"A,M":"M,A"};color:${dark?"#fff":"#171a21"}}
.words{position:absolute;inset-inline-start:64px;top:0;bottom:0;width:${own?490:520}px;display:flex;flex-direction:column;justify-content:center;gap:34px}
.brand{display:flex;align-items:center;gap:16px;font:700 32px M}.brand img{width:56px}
h1{font-size:${title.length>52?46:title.length>34?54:64}px;line-height:${rtl?1.45:1.14};letter-spacing:${rtl?0:"-.035em"};text-wrap:balance}
.shot{position:absolute;inset-inline-start:${own?590:624}px;top:${own?66:92}px;width:${own?690:900}px;border-radius:18px;box-shadow:0 0 0 1px #10172614,0 36px 90px -20px #10172666}</style>
<div class="words"><div class="brand" dir="ltr" style="align-self:flex-start"><img src="${file("icon.svg")}">Dust</div><h1>${esc(title)}</h1></div><img class="shot" src="${own?file(`../scripts/article-shots/${own}-${lang}.webp`):file("shots/"+shot+".webp")}"></html>`};

const dir=fs.mkdtempSync(path.join(os.tmpdir(),"dust-share-")),port=13900+Math.floor(Math.random()*400);
const child=spawn(edge,["--headless=new","--user-data-dir="+dir,"--remote-debugging-port="+port,"--no-first-run","--allow-file-access-from-files","about:blank"],{stdio:"ignore"});
const wait=ms=>new Promise(r=>setTimeout(r,ms));
try{
 let target;for(let i=0;i<60&&!target;i++){await wait(200);try{target=(await(await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x=>x.type==="page")}catch{}}
 const socket=new WebSocket(target.webSocketDebuggerUrl);await new Promise(r=>socket.onopen=r);
 let id=0;const waiting=new Map;socket.onmessage=m=>{const d=JSON.parse(m.data);waiting.get(d.id)?.(d.result)};
 const ask=(method,params={})=>new Promise(r=>{waiting.set(++id,r);socket.send(JSON.stringify({id,method,params}))});
 await ask("Emulation.setDeviceMetricsOverride",{width:1200,height:630,deviceScaleFactor:1,mobile:false});
 fs.mkdirSync(out,{recursive:true});const html=path.join(dir,"page.html");let bytes=0;
 for(const picture of sharePictures()){
  fs.writeFileSync(html,page(picture));
  await ask("Page.navigate",{url:pathToFileURL(html).href});
  await wait(60);await ask("Runtime.evaluate",{awaitPromise:true,expression:"new Promise(r=>document.readyState==='complete'?r():addEventListener('load',r)).then(()=>document.fonts.ready).then(()=>Promise.all([...document.images].map(i=>i.decode())))"});
  const {data}=await ask("Page.captureScreenshot",{format:"png"});
  const jpg=await sharp(Buffer.from(data,"base64")).jpeg({quality:84,mozjpeg:true}).toBuffer();bytes+=jpg.length;
  fs.writeFileSync(path.join(out,picture.name+".jpg"),jpg);
 }
 console.log("pictures:",sharePictures().length,"average KB:",Math.round(bytes/sharePictures().length/1024));
 await ask("Browser.close");
}finally{await wait(500);child.kill();try{fs.rmSync(dir,{recursive:true,force:true,maxRetries:10,retryDelay:200})}catch{}}

const icon=(size,text=svg)=>sharp(Buffer.from(text),{density:144}).resize(size,size).png({compressionLevel:9}).toBuffer();
for(const size of [192,512])fs.writeFileSync(path.join(pub,`icon-${size}.png`),await icon(size));
// iPhones round the corners themselves, so theirs has neither corners nor the line that follows them.
fs.writeFileSync(path.join(pub,"apple-touch-icon.png"),await icon(180,svg.replace(/ rx="118"/,"").replace(/<rect x="7"[^>]*>/,"")));
// The small ones are drawn by hand for the browser: a bigger planet and a thicker ring. They are taken as they are.
const ico=fs.readFileSync(path.join(root,"crates/browser/assets/dust.ico")),wanted=Array.from({length:ico.readUInt16LE(4)},(_,i)=>ico.subarray(6+16*i,22+16*i)).filter(e=>[16,32,48].includes(e[0]));
const head=Buffer.alloc(6+16*wanted.length);head.writeUInt16LE(1,2);head.writeUInt16LE(wanted.length,4);let at=head.length;
const small=wanted.map((e,i)=>{const from=e.readUInt32LE(12),size=e.readUInt32LE(8);e.copy(head,6+16*i);head.writeUInt32LE(at,6+16*i+12);at+=size;return ico.subarray(from,from+size)});
fs.writeFileSync(path.join(pub,"favicon.ico"),Buffer.concat([head,...small]));
console.log("icons done");
