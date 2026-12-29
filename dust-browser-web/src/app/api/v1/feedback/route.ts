import {handleFeedback} from "@/server/feedback";
export const dynamic="force-dynamic";
export async function POST(req:Request){return handleFeedback(req,process.env)}
