import {Suspense} from "react";
import {DynamicBlogArticle} from "@/components/blog";
export const metadata={title:"Dust blog article",robots:{index:false,follow:true}};
export default function Page(){return <Suspense fallback={<div className="page" role="status">Loading…</div>}><DynamicBlogArticle/></Suspense>}
