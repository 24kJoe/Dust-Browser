import {handleContent} from "@/server/cms-api";
export const dynamic="force-dynamic";
export async function GET(req:Request){return handleContent(req,process.env)}

export async function POST(req:Request){return handleContent(req,process.env)}
