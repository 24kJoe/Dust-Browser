import assets from "../dist/assets.mjs";
import {handleAdmin,handleAuth,handleContent} from "../src/server/cms-api.ts";
import {handleApi} from "../src/server/api.mjs";
import {handleAi} from "../src/server/ai/index.ts";
import {handleAccount} from "../src/server/account.ts";
import {handlePicture} from "../src/server/pictures.ts";
import {articlePath,articleSlugFromPath,validArticleSlug} from "../src/lib/article-url.ts";
const types={html:"text/html; charset=utf-8",js:"text/javascript; charset=utf-8",css:"text/css; charset=utf-8",svg:"image/svg+xml",webp:"image/webp",png:"image/png",jpg:"image/jpeg",json:"application/json",txt:"text/plain; charset=utf-8",xml:"application/xml; charset=utf-8",woff2:"font/woff2",ttf:"font/ttf",ico:"image/x-icon",exe:"application/vnd.microsoft.portable-executable",sig:"text/plain; charset=utf-8"};
const security={"X-Content-Type-Options":"nosniff","Referrer-Policy":"strict-origin-when-cross-origin","X-Frame-Options":"SAMEORIGIN","Permissions-Policy":"camera=(), microphone=(), geolocation=()","Strict-Transport-Security":"max-age=31536000; includeSubDomains"};
const esc=s=>String(s).replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"})[c]);
const bytes=key=>Uint8Array.from(atob(assets[key]),c=>c.charCodeAt(0));
function articleHtml(html,post,canonical){
 const title=esc(post.title[0]+" · Dust"),description=esc(post.description[0].slice(0,350));
 html=html.replace(/<title>[^<]*<\/title>/i,"<title>"+title+"</title>").replace(/<meta name="description"[^>]*>/i,"").replace(/<link rel="canonical"[^>]*>/i,"");
 return html.replace("</head>",'<meta name="description" content="'+description+'"><link rel="canonical" href="'+esc(canonical)+'"></head>');
}
const worker={async fetch(request,env){
 const url=new URL(request.url);
 if(url.pathname.startsWith("/api/")){
  const handler=url.pathname.startsWith("/api/admin/")?handleAdmin:url.pathname.startsWith("/api/auth/")?handleAuth:url.pathname.startsWith("/api/v1/content/")?handleContent:url.pathname.startsWith("/api/v1/ai/")?handleAi:/^\/api\/v1\/account(?:\/|$)/.test(url.pathname)?handleAccount:handleApi;
  const res=await handler(request,env);const headers=new Headers(res.headers);for(const [k,v] of Object.entries(security))if(!headers.has(k))headers.set(k,v);return new Response(request.method==="HEAD"?null:res.body,{status:res.status,headers});
 }
 if(!["GET","HEAD"].includes(request.method))return new Response("Method not allowed",{status:405,headers:security});
 if(url.pathname.startsWith("/media/"))return handlePicture(request,env);
 let path=url.pathname;try{path=decodeURIComponent(path)}catch{return new Response("Bad request",{status:400})}
 let key=Object.hasOwn(assets,path)?path:path.endsWith("/")?path+"index.html":path+"/index.html",status=200;
 if(/^\/blog\/article\/?$/.test(path)){
  const slug=url.searchParams.get("slug");if(validArticleSlug(slug))return new Response(null,{status:308,headers:{...security,Location:articlePath(slug),"Cache-Control":"public,max-age=300"}});key="/404.html";status=404;
 }
 const slug=articleSlugFromPath(path);
 if(slug){
  const result=await handleContent(new Request(url.origin+"/api/v1/content/posts/"+slug),env);
  if(result.ok){
   const {post}=await result.json();
   if(!Object.hasOwn(assets,key))key="/blog/article/index.html";
   if(Object.hasOwn(assets,key)){
    const html=articleHtml(new TextDecoder().decode(bytes(key)),post,url.origin+articlePath(slug));
    return new Response(request.method==="HEAD"?null:html,{status:200,headers:{...security,"Content-Type":types.html,"Cache-Control":"no-store"}});
   }
  }else if(result.status===404){key="/404.html";status=404;}
  else if(env.DATABASE_URL){return new Response("Article temporarily unavailable",{status:503,headers:{...security,"Cache-Control":"no-store","Content-Type":types.txt}});}
 }
 if(path==="/sitemap.xml"&&env.DATABASE_URL&&Object.hasOwn(assets,key)){
  const r=await handleContent(new Request(url.origin+"/api/v1/content/posts"),env);
  if(r.ok){const data=await r.json();let xml=new TextDecoder().decode(bytes(key));xml=xml.replace(/<url>\s*<loc>[^<]*\/blog\/[^<]+<\/loc>[\s\S]*?<\/url>/g,"");xml=xml.replace("</urlset>",data.posts.filter(p=>validArticleSlug(p.slug)).map(p=>"<url><loc>"+esc(url.origin+articlePath(p.slug))+"</loc></url>").join("")+"</urlset>");return new Response(request.method==="HEAD"?null:xml,{headers:{...security,"Content-Type":types.xml,"Cache-Control":"public,max-age=60"}});}
 }
 if(!Object.hasOwn(assets,key)){key="/404.html";status=404;}
 if(!Object.hasOwn(assets,key))return new Response("Not Found",{status:404,headers:security});
 const ext=key.split(".").pop();
 // An installer is always saved, under its own name.
 const saved=ext==="exe"?{"Content-Disposition":'attachment; filename="'+key.split("/").pop()+'"'}:{};
 return new Response(request.method==="HEAD"?null:bytes(key),{status,headers:{"Content-Type":types[ext]||"application/octet-stream",...saved,"Cache-Control":key.startsWith("/_next/static/")?"public,max-age=31536000,immutable":"public,max-age=60",...security}});
}};
export default worker;
