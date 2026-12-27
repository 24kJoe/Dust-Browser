import {allArticles,articleMetadata,articlePage} from "@/components/site-pages";
/** Published and changed articles appear within ten minutes. */
export const revalidate=600;
export const generateStaticParams=allArticles;
export const generateMetadata=articleMetadata("ar");
export default articlePage("ar");
