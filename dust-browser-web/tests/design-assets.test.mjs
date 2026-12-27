import assert from "node:assert/strict";
import {readFile,stat} from "node:fs/promises";
import test from "node:test";
test("source-rendered scenes are valid, small WebP assets",async()=>{
 for(const name of ["dunes","mist","silk"]){
  const data=await readFile(new URL("../public/scenes/"+name+".webp",import.meta.url));
  assert.equal(data.subarray(0,4).toString(),"RIFF");
  assert.equal(data.subarray(8,12).toString(),"WEBP");
  assert.ok(data.length<100_000);
 }
});
test("self-hosted Latin and Arabic fonts and licenses are present",async()=>{
 for(const file of ["manrope-regular.ttf","manrope-bold.ttf","arabic-regular.ttf","arabic-bold.ttf","manrope-license.txt","noto-license.txt"]){
  assert.ok((await stat(new URL("../public/fonts/"+file,import.meta.url))).size>1000);
 }
});
