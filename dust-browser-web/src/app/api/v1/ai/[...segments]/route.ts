import {handleAi} from "@/server/ai";
export const dynamic="force-dynamic";
/** An answer comes bit by bit and may take a while. */
export const maxDuration=120;
export async function GET(req:Request){return handleAi(req,process.env)}
export async function POST(req:Request){return handleAi(req,process.env)}
