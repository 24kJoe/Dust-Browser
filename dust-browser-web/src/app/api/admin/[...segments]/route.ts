import {handleAdmin} from "@/server/cms-api";
export const dynamic="force-dynamic";
export async function GET(req:Request){return handleAdmin(req,process.env)}
export async function POST(req:Request){return handleAdmin(req,process.env)}
export async function PATCH(req:Request){return handleAdmin(req,process.env)}
export async function DELETE(req:Request){return handleAdmin(req,process.env)}
