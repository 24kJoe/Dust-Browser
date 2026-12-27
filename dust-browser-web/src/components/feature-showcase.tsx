"use client";
import Link from "./site-context";
import {useSite} from "./site";
const guideLinks:Record<string,string>={workspaces:"manage-profiles",home:"homepage-customization",privacy:"ad-blocking",focus:"focus-mode",passwords:"manage-passwords",extensions:"manage-extensions"};
export function GuideLink({id}:{id:string}){const {t}=useSite();return guideLinks[id]?<Link className="product-text-link" href={"/help/article/"+guideLinks[id]}>{t("Read guide","اقرأ الدليل")}</Link>:null}
