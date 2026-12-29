import type {Localized} from "./blog-content";
import {macRelease} from "./mac-release";
/** The questions people ask first. The homepage and /faq show them, and lib/seo.ts tells search engines and assistants the same words. */
export const faq:{id:string;question:Localized;answer:Localized}[]=[
 {id:"what",question:["What is Dust?","ما هو Dust؟","¿Qué es Dust?"],answer:[
  "Dust is a free web browser for Windows 11. It keeps separate profiles in one window, blocks ads and trackers on your computer, and comes with twelve themes, split view and a focus mode. It is available in English, Arabic and Spanish.",
  "Dust متصفح إنترنت مجاني لويندوز 11. يجمع ملفات شخصية منفصلة في نافذة واحدة، ويحجب الإعلانات والمتتبعات على جهازك، ويأتي باثني عشر ثيمًا وعرض مقسّم ووضع تركيز. وهو متاح بالعربية والإنجليزية والإسبانية.",
  "Dust es un navegador web gratuito para Windows 11. Reúne perfiles separados en una sola ventana, bloquea anuncios y rastreadores en tu equipo e incluye doce temas, pantalla dividida y un modo concentración. Está disponible en español, inglés y árabe."]},
 {id:"free",question:["Is Dust free?","هل Dust مجاني؟","¿Dust es gratis?"],answer:[
  "Yes. Dust is free to download and use, and you don't need an account.",
  "نعم. تحميل Dust واستخدامه مجانيان، ولا تحتاج إلى حساب.",
  "Sí. Descargar y usar Dust es gratis, y no necesitas una cuenta."]},
 {id:"windows",question:["Which computers does Dust run on?","على أي أجهزة يعمل Dust؟","¿En qué equipos funciona Dust?"],answer:macRelease?[
  "Dust runs on Windows 11 computers with a 64-bit Intel or AMD processor (x64), and on Macs with an Apple chip (M1 or newer) and macOS 13 or later. The Mac version is new and can do less than the one for Windows. There is no version for Linux or phones.",
  "يعمل Dust على أجهزة ويندوز 11 بمعالج Intel أو AMD من فئة 64 بت (x64)، وعلى أجهزة ماك بشريحة Apple (M1 أو أحدث) ونظام macOS 13 أو أحدث. نسخة ماك جديدة وفيها مميزات أقل من نسخة ويندوز. لا توجد نسخة لنظام Linux أو الهواتف.",
  "Dust funciona en equipos con Windows 11 y un procesador Intel o AMD de 64 bits (x64), y en Mac con chip de Apple (M1 o posterior) y macOS 13 o posterior. La versión para Mac es nueva y hace menos que la de Windows. No hay versión para Linux ni móviles."]:[
  "Dust runs on Windows 11 computers with a 64-bit Intel or AMD processor (x64). There is no version for macOS, Linux or phones.",
  "يعمل Dust على أجهزة ويندوز 11 بمعالج Intel أو AMD من فئة 64 بت (x64). لا توجد نسخة لنظام macOS أو Linux أو الهواتف.",
  "Dust funciona en equipos con Windows 11 y un procesador Intel o AMD de 64 bits (x64). No hay versión para macOS, Linux ni móviles."]},
 {id:"engine",question:["Which engine does Dust use?","ما المحرك الذي يستخدمه Dust؟","¿Qué motor usa Dust?"],answer:[
  "Dust is written in Rust and shows pages with WebView2, the web engine that comes with Windows 11 and is built on Chromium. Sites that work in Chrome are drawn by the same engine family.",
  "Dust مكتوب بلغة Rust ويعرض الصفحات بمحرك WebView2 الذي يأتي مع ويندوز 11 والمبني على Chromium، أي من عائلة المحرك نفسها التي يستخدمها Chrome.",
  "Dust está escrito en Rust y muestra las páginas con WebView2, el motor web que viene con Windows 11 y está basado en Chromium, la misma familia de motores que usa Chrome."]},
 {id:"ads",question:["Does Dust block ads?","هل يحجب Dust الإعلانات؟","¿Dust bloquea anuncios?"],answer:[
  "Yes. Dust checks pages against public lists of advertisers and trackers on your own computer, and stops many ad windows. One click lets a site show everything. No blocker catches every ad on every site.",
  "نعم. يفحص Dust الصفحات على جهازك بقوائم عامة للمعلنين والمتتبعات، ويوقف كثيرًا من نوافذ الإعلانات. ونقرة واحدة تسمح لموقع بعرض كل شيء. لا يوجد مانع يوقف كل إعلان في كل موقع.",
  "Sí. Dust compara las páginas con listas públicas de anunciantes y rastreadores en tu propio equipo, y detiene muchas ventanas publicitarias. Un clic permite todo en un sitio. Ningún bloqueador detiene todos los anuncios de todos los sitios."]},
 {id:"data",question:["Where does Dust keep my data?","أين يحفظ Dust بياناتي؟","¿Dónde guarda Dust mis datos?"],answer:[
  "History, settings and profiles stay on your computer. If you connect a free account, settings and bookmarks are also kept there. Saved passwords are sealed by your Windows account and never reach our server.",
  "يبقى السجل والإعدادات والملفات الشخصية على جهازك. وإن ربطت حسابًا مجانيًا تُحفظ الإعدادات والإشارات فيه أيضًا. وكلمات المرور المحفوظة مؤمّنة بحسابك في ويندوز ولا تصل إلى خادمنا أبدًا.",
  "El historial, los ajustes y los perfiles se quedan en tu equipo. Si conectas una cuenta gratuita, los ajustes y marcadores se guardan también allí. Las contraseñas guardadas van selladas por tu cuenta de Windows y nunca llegan a nuestro servidor."]},
 {id:"warning",question:["Why does Windows or Chrome warn me about the installer?","لماذا يحذرني ويندوز أو Chrome من المثبّت؟","¿Por qué Windows o Chrome me avisan sobre el instalador?"],answer:[
  "Dust is new and doesn't have a paid publisher certificate yet, so few people have downloaded each version. Compare the file's SHA-256 with the one under File details on the download page before you open it.",
  "Dust جديد ولا يملك شهادة ناشر مدفوعة بعد، وعدد من حمّلوا كل إصدار قليل. قارن بصمة SHA-256 للملف بالموجودة في تفاصيل الملف بصفحة التحميل قبل أن تفتحه.",
  "Dust es nuevo y aún no tiene un certificado de editor de pago, así que poca gente ha descargado cada versión. Compara el SHA-256 del archivo con el de Detalles del archivo en la página de descarga antes de abrirlo."]},
 {id:"updates",question:["How does Dust update?","كيف يتحدّث Dust؟","¿Cómo se actualiza Dust?"],answer:[
  "Dust looks for new versions on this website and checks the maker's signature before it installs one. If the new version doesn't start, the earlier one comes back.",
  "يبحث Dust عن الإصدارات الجديدة في هذا الموقع، ويتحقق من توقيع الصانع قبل التثبيت. وإن لم يعمل الإصدار الجديد، يرجع السابق.",
  "Dust busca versiones nuevas en este sitio y comprueba la firma del autor antes de instalarlas. Si la nueva no arranca, vuelve la anterior."]},
];
