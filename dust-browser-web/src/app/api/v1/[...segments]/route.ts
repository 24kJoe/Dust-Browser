import {handleApi} from "@/server/api.mjs";
export const dynamic="force-dynamic";
export async function GET(request:Request){return handleApi(request,process.env)}
export async function HEAD(request:Request){const r=await handleApi(request,process.env);return new Response(null,{status:r.status,headers:r.headers})}

export async function POST(request:Request){return handleApi(request,process.env)}
