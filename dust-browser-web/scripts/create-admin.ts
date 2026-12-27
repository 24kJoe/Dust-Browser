import {config} from "dotenv";
import {hashPassword} from "better-auth/crypto";
import {neon} from "@neondatabase/serverless";
import {z} from "zod";
config({path:".env.local",quiet:true});config({quiet:true});
const env=z.object({DATABASE_URL:z.string().min(1),DUST_ADMIN_EMAIL:z.email(),DUST_ADMIN_PASSWORD:z.string().min(12).max(128),DUST_ADMIN_NAME:z.string().min(1).max(120).default("Dust Admin")}).safeParse(process.env);
if(!env.success){console.error("Set DATABASE_URL, DUST_ADMIN_EMAIL and DUST_ADMIN_PASSWORD (12+ characters) in your private .env.local.");process.exit(1);}
const {DATABASE_URL,DUST_ADMIN_EMAIL,DUST_ADMIN_PASSWORD,DUST_ADMIN_NAME}=env.data;
try{
 const sql=neon(DATABASE_URL),id=crypto.randomUUID(),accountId=crypto.randomUUID(),password=await hashPassword(DUST_ADMIN_PASSWORD);
 // Atomic: do not promote existing users or overwrite credentials.
 await sql.transaction([sql`insert into "user" (id,name,email,email_verified,role) values (${id},${DUST_ADMIN_NAME},${DUST_ADMIN_EMAIL.toLowerCase()},true,'admin')`,sql`insert into account (id, account_id,provider_id,user_id,password) values (${accountId},${id},'credential',${id},${password})`]);
 console.log("Administrator created. Remove DUST_ADMIN_PASSWORD from your local environment.");
}catch{console.error("Administrator creation failed. Run migrations and use an email that is not already registered.");process.exitCode=1;}
