import {handleAccount} from "@/server/account";
export const dynamic="force-dynamic";
export async function GET(req:Request){return handleAccount(req,process.env)}
export async function POST(req:Request){return handleAccount(req,process.env)}
export async function DELETE(req:Request){return handleAccount(req,process.env)}
export async function PUT(req:Request){return handleAccount(req,process.env)}
