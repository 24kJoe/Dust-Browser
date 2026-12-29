import {Suspense} from "react";
import {notFound} from "next/navigation";
import type {Metadata} from "next";
import Home from "./home";
import {RoutedPage} from "./pages";
import {AccountPage,ResetPage,SignInPage} from "./account";
import {ConnectPage} from "./connect";
import {HelpAsk} from "./help-ask";
import {Blog,LiveBlogArticle} from "./blog";
import {HelpArticlePage,HelpCategoryPage,HelpLanding,HelpReportPage,HelpSearchPage} from "./help";
import type {Language} from "@/lib/browser-data";
import {validArticleSlug} from "@/lib/article-url";
import {findPost,posts,type Post} from "@/lib/blog-content";
import {getArticle,getCategory} from "@/lib/help-content";
import {metadataFor,oldArticles,staticPaths,structuredData} from "@/lib/seo";
import {siteOrigin} from "@/lib/site-url";
import {handleContent} from "@/server/cms-api";

type Path={params:Promise<{path?:string[]}>};
type Article={params:Promise<{id:string}>};
const joined=async(params:Path["params"])=>"/"+((await params).path??[]).join("/");
function Facts({path,lang,article}:{path:string;lang:Language;article?:Post}){return <script type="application/ld+json" dangerouslySetInnerHTML={{__html:JSON.stringify(structuredData(path,lang,article)).replace(/</g,"\\u003c")}}/>}

/** Each language has the same pages. The files in src/app only say which language they are. */
export const allPaths=()=>staticPaths.map(p=>({path:p.split("/").filter(Boolean)}));
export const pageMetadata=(lang:Language)=>async({params}:Path):Promise<Metadata>=>metadataFor(await joined(params),lang);
export const page=(lang:Language)=>async function Page({params}:Path){
 const path=await joined(params);
 return <><Facts path={path} lang={lang}/><Content path={path}/>{path.startsWith("/help")&&path!=="/help/report"&&process.env.DUST_SITE_EXPORT!=="1"&&<HelpAsk/>}</>;
};
function Content({path}:{path:string}){
 const [,first,kind,id]=path.split("/");
 if(path==="/")return <Home/>;
 if(path==="/blog")return <Blog/>;
 if(path==="/sign-in")return <SignInPage/>;
 if(path==="/reset-password")return <ResetPage/>;
 if(path==="/account")return <AccountPage/>;
 if(path==="/connect")return <ConnectPage/>;
 if(path==="/help")return <HelpLanding/>;
 if(path==="/help/report")return <HelpReportPage/>;
 if(path==="/help/search")return <Suspense fallback={<div className="help-shell help-inner"><div className="spinner" aria-label="Loading"/></div>}><HelpSearchPage/></Suspense>;
 if(kind==="article"){const article=getArticle(oldArticles[id]??id);if(!article)notFound();return <HelpArticlePage article={article}/>}
 if(kind==="category"){const category=getCategory(id);if(!category)notFound();return <HelpCategoryPage category={category}/>}
 return <RoutedPage slug={first}/>;
}

/** An article from the administration when it is there, and otherwise the one that came with the website. */
async function find(slug:string):Promise<Post|null>{
 if(!validArticleSlug(slug))return null;
 const own=findPost(slug)??null;
 if(process.env.DUST_SITE_EXPORT==="1"||!process.env.DATABASE_URL)return own;
 const r=await handleContent(new Request(siteOrigin()+"/api/v1/content/posts/"+slug),process.env);
 if(!r.ok)return own;
 const {post:p}=await r.json();
 return {id:p.slug,category:p.category,image:p.image,title:p.title,description:p.description,paragraphs:p.paragraphs,date:own?.date??p.publishedAt};
}
export const allArticles=()=>posts.map(p=>({id:p.id}));
export const articleMetadata=(lang:Language)=>async({params}:Article):Promise<Metadata>=>{const slug=(await params).id,post=await find(slug);if(!post)notFound();return metadataFor("/blog/"+slug,lang,post)};
export const articlePage=(lang:Language)=>async function Page({params}:Article){
 const slug=(await params).id,post=await find(slug);if(!post)notFound();
 return <><Facts path={"/blog/"+slug} lang={lang} article={post}/><LiveBlogArticle slug={slug} fallback={post}/></>;
};
