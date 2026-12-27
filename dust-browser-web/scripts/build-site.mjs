import {readdir,readFile,writeFile,mkdir,rename,rm,stat} from "node:fs/promises";
import {join} from "node:path";
import {spawnSync} from "node:child_process";
import {build} from "esbuild";
const api="src/app/api",temp=".api-export-tmp";
await rm(temp,{recursive:true,force:true});
await rename(api,temp);
try{
 const r=spawnSync(process.execPath,["node_modules/next/dist/bin/next","build"],{env:{...process.env,DUST_SITE_EXPORT:"1",NEXT_TELEMETRY_DISABLED:"1"},stdio:"inherit"});
 if(r.status!==0)throw Error("Next.js export failed");
}finally{await rename(temp,api);}
const assets={};
async function walk(dir){for(const item of await readdir(dir,{withFileTypes:true})){const full=join(dir,item.name);if(item.isDirectory())await walk(full);else if(item.isFile()&&!full.endsWith(".map")){// Next asks for these parts of a page with dots between their names. On Windows it writes them as folders.
 const key=("/"+full.slice(4).replaceAll("\\","/")).replace(/\/__next\..+$/,part=>"/"+part.slice(1).replaceAll("/","."));assets[key]=(await readFile(full)).toString("base64")}}}
await walk("out");
await mkdir("dist/server",{recursive:true});
await writeFile("dist/assets.mjs","export default "+JSON.stringify(assets));
await build({entryPoints:["scripts/site-worker.mjs"],bundle:true,format:"esm",platform:"browser",target:"es2022",outfile:"dist/server/index.js",minify:true});
console.log("Worker bundle",(await stat("dist/server/index.js")).size,"bytes");
await rm("dist/assets.mjs");
