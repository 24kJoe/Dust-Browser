import {NextResponse,type NextRequest} from "next/server";
/**
 * The first look at a request, before any page or route runs. It turns away what is wrong for certain.
 * It is not what protects the data: every route checks the session, the role and the origin itself.
 */
const MOST=4_200_000;
const refuse=(status:number,code:string,message:string)=>NextResponse.json({error:{code,message}},{status,headers:{"Cache-Control":"no-store","X-Content-Type-Options":"nosniff"}});
export function proxy(req:NextRequest){
 const {pathname}=req.nextUrl;
 if(pathname.startsWith("/api/")){
  if(req.method==="GET"||req.method==="HEAD")return NextResponse.next();
  // Browsers say where a request comes from, and pages can't change it. Dust and other programs don't send this.
  const from=req.headers.get("sec-fetch-site");
  if(from&&from!=="same-origin")return refuse(403,"CROSS_SITE","Requests from other websites are not accepted.");
  if(Number(req.headers.get("content-length")??0)>MOST)return refuse(413,"TOO_LARGE","The request is too large.");
  return NextResponse.next();
 }
 // Without a session there is nothing to show, so the way leads to the sign-in page at once.
 if(req.cookies.has("better-auth.session_token")||req.cookies.has("__Secure-better-auth.session_token"))return NextResponse.next();
 const [,lang]=/^\/(ar|es)\//.exec(pathname)??[],to=req.nextUrl.clone();
 to.pathname=(lang?"/"+lang:"")+"/sign-in";to.search="?next="+pathname.replace(/\/$/,"");
 return NextResponse.redirect(to,307);
}
export const config={matcher:["/api/:path*","/admin/:path*","/account","/ar/account","/es/account","/connect","/ar/connect","/es/connect"]};
