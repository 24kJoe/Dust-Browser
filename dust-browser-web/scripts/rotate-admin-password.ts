import {config} from "dotenv";
import {hashPassword} from "better-auth/crypto";
import {neon} from "@neondatabase/serverless";
import {z} from "zod";
config({path:".env.local",quiet:true});config({quiet:true});
const data=z.object({DATABASE_URL:z.string().min(1),DUST_ADMIN_EMAIL:z.email(),DUST_ADMIN_PASSWORD:z.string().min(12).max(128)}).safeParse(process.env);
if(!data.success){console.error("Set DATABASE_URL, DUST_ADMIN_EMAIL and the new DUST_ADMIN_PASSWORD (12+ characters) privately.");process.exit(1);}
try{
 const {DATABASE_URL,DUST_ADMIN_EMAIL,DUST_ADMIN_PASSWORD}=data.data;
 const sql=neon(DATABASE_URL);
 const password=await hashPassword(DUST_ADMIN_PASSWORD);
 // Only an existing administrator's credential is changed; no new account or promotion.
 // Changing credentials and invalidating current sessions happen in one batch.
 const email=DUST_ADMIN_EMAIL.toLowerCase();
 const [updated]=await sql.transaction([
  sql`UPDATE account SET password=${password},updated_at=now() WHERE provider_id='credential' AND user_id IN (SELECT id FROM "user" WHERE email=${email} AND role='admin') RETURNING id`,
  sql`DELETE FROM session WHERE user_id IN (SELECT id FROM "user" WHERE email=${email} AND role='admin')`
 ]);
 if(updated.length!==1){console.error("Administrator credential was not found.");process.exitCode=1;}
 else console.log("Administrator password rotated and existing sessions invalidated. Remove the password from your local environment.");
}catch{console.error("Password rotation failed. Verify the private configuration.");process.exitCode=1;}
