import {allPaths,page,pageMetadata} from "@/components/site-pages";
/** Any other address is a real "not found", not an empty page. */
export const dynamicParams=false;
export const generateStaticParams=allPaths;
export const generateMetadata=pageMetadata("es");
export default page("es");
