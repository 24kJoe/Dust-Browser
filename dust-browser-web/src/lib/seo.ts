import type {Metadata,MetadataRoute} from "next";
import type {Language} from "./browser-data";
import {posts,type Localized,type Post} from "./blog-content";
import {articles,categories,getArticle,getCategory} from "./help-content";
import {faq} from "./faq";
import {firstReleases} from "./first-releases";
import {spanish} from "./i18n";
import {languageIndex,languages,localPath} from "./locale";
import {siteOrigin} from "./site-url";

/**
 * Everything that search engines, assistants and shared links are told about the website.
 * A page is known by its English address ("/help"); its other languages follow from that.
 */
export const siteName="Dust Browser";
const origin=siteOrigin();
const locales:Record<Language,string>={en:"en_US",ar:"ar_EG",es:"es_ES"};
const pick=(text:Localized,lang:Language)=>text[languageIndex[lang]];
const pair=([en,ar]:readonly [string,string]):Localized=>[en,ar,spanish(en)];
export const absolute=(path:string,lang:Language="en")=>origin+(localPath(path,lang)==="/"?"":localPath(path,lang));

type Entry={title:Localized;description:Localized;
 /** The picture for shared links, in public/share. */
 image?:string;
 /** The page that says the same, and that search engines should show. */
 same?:string;
 hidden?:boolean};
const pages:Record<string,Entry>={
 "/":{image:"home",title:["Dust: a free browser for Windows 11 with ad blocking","Dust: متصفح مجاني لويندوز 11 يحجب الإعلانات","Dust: navegador gratis para Windows 11 sin anuncios"],description:["Download Dust, a free Windows 11 browser with separate profiles in one window, ad and tracker blocking, split view, focus mode and twelve themes. No account.","حمّل Dust، متصفح مجاني لويندوز 11: ملفات شخصية منفصلة في نافذة واحدة، وحجب للإعلانات والمتتبعات، وعرض مقسّم، ووضع تركيز، واثنا عشر ثيمًا. من دون حساب.","Descarga Dust, un navegador gratis para Windows 11 con perfiles separados en una ventana, bloqueo de anuncios, pantalla dividida, concentración y doce temas."]},
 "/features":{image:"features",title:["Features: profiles, ad blocking, split view and more","المميزات: ملفات شخصية وحجب إعلانات وعرض مقسّم","Funciones: perfiles, bloqueo de anuncios y más"],description:["See what Dust does: separate profiles, local ad blocking, split view, focus mode, saved passwords and extensions, and what is planned next.","تعرّف على ما يفعله Dust: ملفات شخصية منفصلة، وحجب إعلانات على جهازك، وعرض مقسّم، ووضع تركيز، وكلمات مرور وإضافات، وما هو قادم.","Descubre qué hace Dust: perfiles separados, bloqueo de anuncios local, pantalla dividida, concentración, contraseñas y extensiones, y lo que viene."]},
 "/download":{image:"download",title:["Download Dust for Windows 11","تحميل متصفح Dust لويندوز 11","Descargar Dust para Windows 11"],description:["Get the latest Dust installer for Windows 11. It is free, about 6 MB and needs no account. Each file has a SHA-256 to compare.","حمّل أحدث مثبّت لمتصفح Dust على ويندوز 11. مجاني، حجمه نحو 6 ميجابايت، ومن دون حساب. ومع كل ملف بصمة SHA-256 للمقارنة.","Consigue el último instalador de Dust para Windows 11. Es gratis, ocupa unos 6 MB y no pide cuenta. Cada archivo lleva su SHA-256."]},
 "/personalization":{image:"personalization",title:["Themes and customization","الثيمات والتخصيص","Temas y personalización"],description:["Choose one of twelve themes, use your own pictures, shape the window and tabs, and arrange the toolbar and homepage of Dust.","اختر واحدًا من اثني عشر ثيمًا، واستخدم صورك، وغيّر شكل النافذة والتبويبات، ورتّب شريط الأدوات والصفحة الرئيسية في Dust.","Elige entre doce temas, usa tus imágenes, da forma a la ventana y las pestañas, y ordena la barra y la página de inicio de Dust."]},
 "/productivity":{image:"productivity",title:["Focus mode, split view and work profiles","وضع التركيز والعرض المقسّم وملفات العمل","Concentración, pantalla dividida y perfiles"],description:["Keep work and personal browsing apart, close distracting sites for a while and put up to four tabs side by side in Dust.","افصل تصفح العمل عن الشخصي، وأغلق المواقع المشتتة لفترة، وضع حتى أربعة تبويبات جنبًا إلى جنب في Dust.","Separa el trabajo de lo personal, cierra un rato los sitios que distraen y pon hasta cuatro pestañas juntas en Dust."]},
 "/privacy-protection":{image:"privacy-protection",title:["Ad blocking and privacy protection","حجب الإعلانات وحماية الخصوصية","Bloqueo de anuncios y privacidad"],description:["How Dust stops ads, trackers and fake robot checks on your computer, tries HTTPS first, and what stays on your device.","كيف يوقف Dust الإعلانات والمتتبعات وصفحات «أثبت أنك إنسان» المزيفة على جهازك، ويجرب HTTPS أولًا، وما الذي يبقى عندك.","Cómo Dust detiene anuncios, rastreadores y falsas pruebas de robot en tu equipo, prueba HTTPS primero y qué se queda en él."]},
 "/passwords-extensions":{image:"passwords-extensions",title:["Passwords and extensions","كلمات المرور والإضافات","Contraseñas y extensiones"],description:["Save passwords on your own computer, sealed by Windows, bring them from another browser and add the extensions you use every day.","احفظ كلمات المرور على جهازك مؤمّنة بويندوز، وانقلها من متصفح آخر، وأضف الإضافات التي تستخدمها كل يوم.","Guarda contraseñas en tu equipo, selladas por Windows, tráelas de otro navegador y añade las extensiones que usas a diario."]},
 "/whats-new":{image:"whats-new",title:["What's new in Dust","الجديد في Dust","Novedades de Dust"],description:["See what the latest version of Dust brought: a new look, themes, profiles, updates and better ad blocking.","شاهد ما جاء به آخر إصدار من Dust: شكل جديد وثيمات وملفات شخصية وتحديثات وحجب إعلانات أفضل.","Mira qué trae la última versión de Dust: nuevo aspecto, temas, perfiles, actualizaciones y mejor bloqueo de anuncios."]},
 "/releases":{title:["Release notes and versions","الإصدارات وملاحظاتها","Versiones y notas"],description:["Every published version of Dust, with what changed, its installer and its SHA-256.","كل إصدار منشور من Dust، وما تغيّر فيه، ومثبّته، وبصمة SHA-256 الخاصة به.","Todas las versiones publicadas de Dust, con sus cambios, su instalador y su SHA-256."]},
 "/changelog":{same:"/releases",title:["Changelog","سجل التغييرات","Registro de cambios"],description:["What changed in every published version of Dust.","ما تغيّر في كل إصدار منشور من Dust.","Qué cambió en cada versión publicada de Dust."]},
 "/system-requirements":{title:["System requirements","متطلبات النظام","Requisitos del sistema"],description:["What your computer needs to run Dust: Windows 11, a 64-bit processor and WebView2.","ما يحتاجه جهازك لتشغيل Dust: ويندوز 11 ومعالج 64 بت وWebView2.","Qué necesita tu equipo para Dust: Windows 11, un procesador de 64 bits y WebView2."]},
 "/updates":{title:["Check for updates","التحقق من التحديثات","Buscar actualizaciones"],description:["See whether a newer version of Dust is out and how signed updates are checked before they are installed.","اعرف هل صدر إصدار أحدث من Dust، وكيف يُتحقق من التحديثات الموقّعة قبل تثبيتها.","Comprueba si hay una versión más nueva de Dust y cómo se verifican las actualizaciones firmadas."]},
 "/docs":{title:["Documentation","التوثيق","Documentación"],description:["How Dust works, where it keeps its files and how to use the website's public API.","كيف يعمل Dust، وأين يحفظ ملفاته، وكيف تستخدم واجهة الموقع البرمجية العامة.","Cómo funciona Dust, dónde guarda sus archivos y cómo usar la API pública del sitio."]},
 "/faq":{title:["Questions about Dust, answered","أسئلة عن Dust وإجاباتها","Preguntas sobre Dust, respondidas"],description:["Is Dust free? Does it block ads? Which Windows does it need, and why is there a warning on download? Short answers.","هل Dust مجاني؟ هل يحجب الإعلانات؟ أي ويندوز يحتاج؟ ولماذا يظهر تحذير عند التحميل؟ إجابات قصيرة.","¿Dust es gratis? ¿Bloquea anuncios? ¿Qué Windows necesita y por qué sale un aviso al descargar? Respuestas breves."]},
 "/roadmap":{title:["Roadmap","خارطة الطريق","Hoja de ruta"],description:["What Dust can do today, what is being built and what is planned. A direction, not a promise of dates.","ما يستطيعه Dust اليوم، وما يُبنى الآن، وما هو مخطط. اتجاه وليس وعدًا بمواعيد.","Qué hace Dust hoy, qué se está construyendo y qué está previsto. Una dirección, no una promesa de fechas."]},
 "/status":{title:["System status","حالة النظام","Estado del sistema"],description:["Whether Dust's website and its update service answer right now.","هل يستجيب موقع Dust وخدمة التحديثات الآن.","Si el sitio de Dust y su servicio de actualizaciones responden ahora mismo."]},
 "/about":{title:["About Dust","عن Dust","Sobre Dust"],description:["Dust is an independent Windows browser written in Rust on WebView2.","Dust متصفح مستقل لويندوز مكتوب بلغة Rust فوق WebView2.","Dust es un navegador independiente para Windows, escrito en Rust sobre WebView2."]},
 "/security":{title:["Security","الأمان","Seguridad"],description:["How Dust protects passwords, checks updates and handles dangerous pages, and how to report a security problem.","كيف يحمي Dust كلمات المرور ويتحقق من التحديثات ويتعامل مع الصفحات الخطرة، وكيف تبلغ عن مشكلة أمنية.","Cómo Dust protege contraseñas, verifica actualizaciones y trata páginas peligrosas, y cómo avisar de un fallo de seguridad."]},
 "/connect":{hidden:true,title:["Connect Dust","ربط Dust","Conectar Dust"],description:["Connect Dust to your account, so that your settings stay with you.","اربط Dust بحسابك لتبقى إعداداتك معك.","Conecta Dust a tu cuenta para conservar tus ajustes."]},
 "/reset-password":{hidden:true,title:["New password","كلمة مرور جديدة","Nueva contraseña"],description:["Choose a new password for your Dust account.","اختر كلمة مرور جديدة لحسابك في Dust.","Elige una nueva contraseña para tu cuenta de Dust."]},
 "/sign-in":{hidden:true,title:["Sign in","تسجيل الدخول","Iniciar sesión"],description:["Sign in to Dust, or make an account.","سجّل الدخول إلى Dust أو أنشئ حسابًا.","Inicia sesión en Dust o crea una cuenta."]},
 "/account":{hidden:true,title:["Your account","حسابك","Tu cuenta"],description:["Your Dust account and what is connected to it.","حسابك في Dust وما هو مرتبط به.","Tu cuenta de Dust y lo que está conectado."]},
 "/privacy":{title:["Privacy","الخصوصية","Privacidad"],description:["What Dust and its website keep, what they send, and how to turn it off.","ما الذي يحفظه Dust وموقعه، وما الذي يرسلانه، وكيف توقفه.","Qué guardan Dust y su web, qué envían y cómo desactivarlo."]},
 "/terms":{title:["Terms","الشروط","Condiciones"],description:["The terms for using Dust and its website.","شروط استخدام Dust وموقعه.","Las condiciones para usar Dust y su web."]},
 "/accessibility":{title:["Accessibility","إمكانية الوصول","Accesibilidad"],description:["Keyboard use, contrast, reduced motion and right-to-left support in Dust and on its website.","الاستخدام بلوحة المفاتيح والتباين وتقليل الحركة ودعم الاتجاه من اليمين في Dust وموقعه.","Uso con teclado, contraste, movimiento reducido y escritura de derecha a izquierda en Dust y su web."]},
 "/contact":{title:["Contact","التواصل","Contacto"],description:["How to reach the people behind Dust and report a problem.","كيف تتواصل مع صنّاع Dust وتبلغ عن مشكلة.","Cómo contactar con quienes hacen Dust y avisar de un problema."]},
 "/blog":{image:"blog",title:["Blog: news and browsing guides","المدونة: أخبار وأدلة للتصفح","Blog: noticias y guías de navegación"],description:["News about Dust, and guides to profiles, privacy and calmer browsing on Windows.","أخبار Dust وأدلة عن الملفات الشخصية والخصوصية وتصفح أهدأ على ويندوز.","Noticias de Dust y guías sobre perfiles, privacidad y una navegación más tranquila en Windows."]},
 "/help":{image:"help",title:["Help center","مركز المساعدة","Centro de ayuda"],description:["Step-by-step help for installing Dust, profiles, tabs, privacy, passwords, extensions and problems.","مساعدة خطوة بخطوة لتثبيت Dust والملفات الشخصية والتبويبات والخصوصية وكلمات المرور والإضافات والمشكلات.","Ayuda paso a paso para instalar Dust, perfiles, pestañas, privacidad, contraseñas, extensiones y problemas."]},
 "/help/search":{hidden:true,title:["Search help","البحث في المساعدة","Buscar en la ayuda"],description:["Search Dust's help articles.","ابحث في مقالات مساعدة Dust.","Busca en los artículos de ayuda de Dust."]},
 "/help/report":{hidden:true,title:["Report an issue","الإبلاغ عن مشكلة","Informar de un problema"],description:["Tell the people behind Dust what went wrong.","أخبر صنّاع Dust بما حدث.","Cuenta a quienes hacen Dust qué ha fallado."]},
};
/** Old addresses of help articles, and the article that has their content now. */
export const oldArticles:Record<string,string>={"fix-linker":"install-problems","build-from-source":"version-information","package-installer":"verify-installer","test-dust":"diagnostic-information"};

function entryOf(path:string):Entry|undefined{
 if(pages[path])return pages[path];
 const [,kind,sort,id]=path.split("/");
 if(kind==="help"&&sort==="article"){const a=getArticle(oldArticles[id]??id);return a&&{image:"help",title:pair(a.title),description:pair(a.summary),same:oldArticles[id]&&"/help/article/"+a.id}}
 if(kind==="help"&&sort==="category"){const c=getCategory(id);return c&&{image:"help",title:pair(c.title),description:pair(c.description)}}
 if(kind==="blog"){const p=posts.find(p=>p.id===sort);return p&&{image:p.id,title:p.title,description:p.description}}
}
/** What stands in the sitemap: every page that can be found, once. */
export const publicPaths=[...Object.keys(pages).filter(p=>!pages[p].hidden&&!pages[p].same),...categories.map(c=>"/help/category/"+c.id),...articles.map(a=>"/help/article/"+a.id),...posts.map(p=>"/blog/"+p.id)];
/** The pages that are not articles of the blog, with the hidden ones and the old addresses. */
export const staticPaths=[...Object.keys(pages),...categories.map(c=>"/help/category/"+c.id),...articles.map(a=>"/help/article/"+a.id),...Object.keys(oldArticles).map(id=>"/help/article/"+id)];

const alternates=(path:string)=>({...Object.fromEntries(languages.map(l=>[l,absolute(path,l)])),"x-default":absolute(path)});
type Article=Pick<Post,"title"|"description">&{date?:string|null;image?:string};
/** Title, description, address, languages and the picture for shared links of one page. */
export function metadataFor(path:string,lang:Language,article?:Article):Metadata{
 const entry:Entry=article?{...article,image:pages[path]||posts.some(p=>"/blog/"+p.id===path)?path.split("/").pop():"blog"}:entryOf(path)??pages["/"];
 const title=pick(entry.title,lang),description=pick(entry.description,lang),url=absolute(entry.same||path,lang),blog=path.startsWith("/blog/");
 const images=[{url:origin+"/share/"+(entry.image??"home")+"-"+lang+".jpg",width:1200,height:630,alt:title}];
 return {
  metadataBase:new URL(origin),applicationName:siteName,
  title:path==="/"?{absolute:title}:{absolute:title+(title.includes("Dust")?"":" · Dust")},description,
  alternates:{canonical:url,...(entry.hidden?{}:{languages:alternates(entry.same||path)})},
  robots:entry.hidden?{index:false,follow:true}:{index:true,follow:true,googleBot:{index:true,follow:true,"max-image-preview":"large","max-snippet":-1,"max-video-preview":-1}},
  openGraph:{type:blog?"article":"website",siteName,title,description,url,locale:locales[lang],alternateLocale:languages.filter(l=>l!==lang).map(l=>locales[l]),images,...(blog&&article?.date?{publishedTime:article.date}:{})},
  twitter:{card:"summary_large_image",title,description,images},
  // The number makes browsers forget the icon they kept from before.
  icons:{icon:[{url:"/favicon.ico?v=4",sizes:"16x16 32x32 48x48"},{url:"/icon-192.png?v=4",sizes:"192x192",type:"image/png"}],apple:"/apple-touch-icon.png?v=4"},
  manifest:"/manifest.webmanifest",
  // The words that Google Search Console and Bing Webmaster Tools give the owner.
  verification:{google:process.env.DUST_GOOGLE_VERIFICATION||undefined,...(process.env.DUST_BING_VERIFICATION?{other:{"msvalidate.01":process.env.DUST_BING_VERIFICATION}}:{})},
 };
}

/** The same facts as on the page, in the form that search engines read. Nothing here that a visitor cannot see. */
export function structuredData(path:string,lang:Language,article?:Article){
 const maker={"@type":"Organization","@id":origin+"/#maker",name:siteName,url:origin,logo:{"@type":"ImageObject",url:origin+"/icon-512.png",width:512,height:512}};
 const graph:Record<string,unknown>[]=[maker,{"@type":"WebSite","@id":origin+"/#website",name:siteName,alternateName:"Dust",url:origin,inLanguage:[...languages],publisher:{"@id":maker["@id"]}}];
 const entry=article??entryOf(path);
 if(!entry)return {"@context":"https://schema.org","@graph":graph};
 const title=pick(entry.title,lang),description=pick(entry.description,lang),url=absolute(path,lang);
 if(path==="/"||path==="/download"){
  const latest=firstReleases[0];
  graph.push({"@type":"SoftwareApplication","@id":origin+"/#dust",name:"Dust",alternateName:siteName,description:pick(faq[0].answer,lang),url:absolute("/",lang),applicationCategory:"BrowserApplication",operatingSystem:"Windows 11",processorRequirements:"x64",inLanguage:[...languages],isAccessibleForFree:true,offers:{"@type":"Offer",price:"0",priceCurrency:"USD"},publisher:{"@id":maker["@id"]},screenshot:[origin+"/shots/dust.webp",origin+"/shots/settings.webp"],downloadUrl:absolute("/download",lang),
   ...(latest?{softwareVersion:latest.version,datePublished:latest.publishedAt,fileSize:Math.round(latest.assets[0].size/1048576*10)/10+" MB"}:{})});
 }
 if(path==="/faq")graph.push({"@type":"FAQPage","@id":url+"#questions",inLanguage:lang,mainEntity:faq.map(q=>({"@type":"Question",name:pick(q.question,lang),acceptedAnswer:{"@type":"Answer",text:pick(q.answer,lang)}}))});
 const blog=path.startsWith("/blog/"),help=path.startsWith("/help/article/");
 if(blog||help)graph.push({"@type":blog?"BlogPosting":"TechArticle","@id":url+"#article",headline:title,description,inLanguage:lang,mainEntityOfPage:url,image:metadataImage(path,lang),author:{"@id":maker["@id"]},publisher:{"@id":maker["@id"]},...(article?.date?{datePublished:article.date}:{})});
 if(path!=="/"){
  const up=[["/",pick(["Home","الرئيسية","Inicio"],lang)]];
  const found=getArticle(path.split("/")[3]??"");
  if(blog)up.push(["/blog",pick(["Blog","المدونة","Blog"],lang)]);
  if(path.startsWith("/help/"))up.push(["/help",pick(pages["/help"].title,lang)]);
  if(help&&found){const c=getCategory(found.category);if(c)up.push(["/help/category/"+c.id,pick(pair(c.title),lang)])}
  graph.push({"@type":"BreadcrumbList",itemListElement:[...up,[path,title]].map(([p,name],i)=>({"@type":"ListItem",position:i+1,name,item:absolute(p,lang)}))});
 }
 return {"@context":"https://schema.org","@graph":graph};
}
const metadataImage=(path:string,lang:Language)=>origin+"/share/"+(entryOf(path)?.image??"blog")+"-"+lang+".jpg";

/** What the picture of an article shows: a page of Dust from scripts/article-shots, in the language of the article, and the colors behind it. */
const articleShots:Record<string,readonly [string,string]>={"dust-0-15-3-one-size-for-a-site":["look","dunes"],"dust-0-15-2-messages-reach-you":["groups","aurora"],"dust-0-15-1-websites-that-said-no":["ads","dunes"],"the-assistant-in-dust":["ai","aurora"],"dust-0-14-a-calmer-new-tab":["home","dust-dark"],"dust-0-13-ai-only-if-you-want-it":["ai","dust"],"dust-0-12-1-updates-by-itself":["updates","ocean"],"bring-everything-from-your-old-browser":["bring","aurora"],"how-dust-saves-memory":["memory","forest"],"dust-0-12-is-here":["groups","rose"],"dust-on-an-old-computer":["dark","dust-dark"],"passwords-that-stay-with-you":["passwords","dunes"],"fewer-ads-fewer-fake-windows":["ads","dust"],"dust-0-11-3-lighter-on-laptops":["privacy","ocean"],"tabs-at-the-side-and-groups":["sidetabs","forest"],"dust-0-11-2-opens-faster":["dunes","dunes"],"dust-0-11-1-an-address-for-every-page":["look","dust"],"dust-0-11-is-here":["customize","rose"],"first-ten-minutes-with-dust":["keys","aurora"],"what-dust-tells-us-when-it-fails":["report","dunes"],"separate-your-work-and-personal-browsing":["profiles","ocean"],"understand-your-privacy-controls":["sites","rose"],"how-dust-releases-work":["about","forest"]};
/** The pictures that scripts/share-pictures.mjs draws, each with a real picture of Dust. */
export function sharePictures(){
 const shots:Record<string,string>={download:"aurora",personalization:"dunes",productivity:"forest","privacy-protection":"dust-dark","passwords-extensions":"settings","whats-new":"ocean",blog:"rose",help:"settings"};
 return [...Object.values(pages),...posts.map(p=>({...p,image:p.id}))].filter(e=>e.image).flatMap(e=>languages.map(lang=>({name:e.image+"-"+lang,title:pick(e.title,lang),shot:articleShots[e.image!]?.[1]??shots[e.image!]??"dust",page:articleShots[e.image!]?.[0]??"",lang})));
}
export function sitemapEntries():MetadataRoute.Sitemap{
 const newest=firstReleases[0]?.publishedAt;
 const changed=(path:string)=>path.startsWith("/blog/")?posts.find(p=>"/blog/"+p.id===path)?.date:["/","/download","/releases","/whats-new"].includes(path)?newest:undefined;
 return publicPaths.flatMap(path=>languages.map(lang=>({url:absolute(path,lang)||origin,...(changed(path)?{lastModified:changed(path)!}:{}),alternates:{languages:alternates(path)},...(path==="/"?{images:[origin+"/shots/dust.webp",origin+"/shots/settings.webp"]}:{})})));
}
/** Search engines and assistants are welcome alike. */
export const robotsRules:MetadataRoute.Robots={rules:{userAgent:"*",allow:"/",disallow:["/api/","/admin"]},sitemap:origin+"/sitemap.xml",host:origin};

/** llms.txt: a short guide to the website for assistants. With `full`, the answers and help themselves. */
export function guideForAssistants(full=false){
 const line=(path:string)=>{const e=entryOf(path)!;return `- [${e.title[0]}](${absolute(path)}): ${e.description[0]}`};
 const latest=firstReleases[0],list=(paths:string[])=>paths.map(line).join("\n");
 const head=`# Dust Browser\n\n> ${faq[0].answer[0]}\n\n- Latest version: ${latest?latest.version+" ("+latest.publishedAt.slice(0,10)+")":"see the download page"}\n- System: Windows 11, x64\n- Price: free, no account\n- Engine: WebView2 (Chromium); written in Rust\n- Languages: English, Arabic (${absolute("/","ar")}), Spanish (${absolute("/","es")})\n- Download: ${absolute("/download")}\n`;
 const questions=`## Questions and answers\n\n${faq.map(q=>`### ${q.question[0]}\n\n${q.answer[0]}`).join("\n\n")}\n`;
 if(!full)return `${head}\n${questions}\n## Main pages\n\n${list(["/features","/download","/personalization","/productivity","/privacy-protection","/passwords-extensions","/whats-new","/releases","/system-requirements","/security","/privacy"])}\n\n## Help\n\n${list(articles.map(a=>"/help/article/"+a.id))}\n\n## Blog\n\n${list(posts.map(p=>"/blog/"+p.id))}\n\n## Optional\n\n- [All of this in one file](${origin}/llms-full.txt)\n`;
 const help=articles.map(a=>`### ${a.title[0]}\n\n${absolute("/help/article/"+a.id)}\n\n${a.summary[0]}\n\n${a.steps.map((s,i)=>`${i+1}. ${s[0]}`).join("\n")}${a.note?`\n\nNote: ${a.note[0]}`:""}`).join("\n\n");
 const blog=posts.map(p=>`### ${p.title[0]}\n\n${absolute("/blog/"+p.id)}\n\n${p.description[0]}\n\n${p.paragraphs.map(s=>`**${s.title[0]}.** ${s.body[0]}`).join("\n\n")}`).join("\n\n");
 return `${head}\n${questions}\n## Help articles\n\n${help}\n\n## Blog\n\n${blog}\n`;
}
