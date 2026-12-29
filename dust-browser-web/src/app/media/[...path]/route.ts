import {handlePicture} from "@/server/pictures";
export async function GET(req:Request){return handlePicture(req,process.env)}
