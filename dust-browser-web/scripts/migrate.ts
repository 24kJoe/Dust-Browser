import {config} from "dotenv";
import {neon} from "@neondatabase/serverless";
import {readMigrationFiles} from "drizzle-orm/migrator";
config({path:".env.local",quiet:true});config({quiet:true});
const url=process.env.DATABASE_URL;
if(!url){console.error("Set DATABASE_URL in your private environment.");process.exit(1);}
try {
 const sql=neon(url);
 const migrations=readMigrationFiles({migrationsFolder:"./drizzle"});
 // Keep the standard Drizzle journal and use Neon HTTP batched transactions.
 await sql.transaction([
  sql`CREATE SCHEMA IF NOT EXISTS drizzle`,
  sql`CREATE TABLE IF NOT EXISTS drizzle.__drizzle_migrations (id SERIAL PRIMARY KEY, hash text NOT NULL, created_at bigint)`
 ]);
 const applied=await sql`SELECT hash, created_at FROM drizzle.__drizzle_migrations ORDER BY created_at, id`;
 if(applied.length>migrations.length||applied.some((row,i)=>row.hash!==migrations[i].hash||Number(row.created_at)!==migrations[i].folderMillis)){
  throw new Error("Migration history does not match committed files");
 }
 for(const migration of migrations.slice(applied.length)){
  const statements=migration.sql.filter(s=>s.trim()).map(s=>sql.query(s,[]));
  await sql.transaction([
   sql`LOCK TABLE drizzle.__drizzle_migrations IN EXCLUSIVE MODE`,
   ...statements,
   sql`INSERT INTO drizzle.__drizzle_migrations (hash,created_at) VALUES (${migration.hash},${migration.folderMillis})`
  ]);
  console.log("Applied migration:", migration.folderMillis);
 }
 console.log("Database migrations verified:", migrations.length);
}catch(e){
 const code=typeof e==="object"&&e&&"code" in e?String(e.code):"MIGRATION_FAILED";
 console.error("Migration stopped:",code,". Verify the connection and migration history; no pending migration is partially applied.");
 process.exitCode=1;
}
