import type {Metadata} from "next";
import {Root} from "@/components/root";
import NotFoundPage from "@/components/not-found-page";
export const metadata:Metadata={title:"Page not found · Dust",robots:{index:false,follow:true}};
export default function GlobalNotFound(){return <Root><NotFoundPage/></Root>}
