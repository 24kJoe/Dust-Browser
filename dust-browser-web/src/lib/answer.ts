export type Part={from?:string;articles?:string[];text?:string;end?:string};
/** Reads an answer of the assistant while it comes. The lines may be cut anywhere, also inside a letter. */
export async function *readAnswer(body:ReadableStream<Uint8Array>):AsyncGenerator<Part>{
 const reader=body.getReader(),decoder=new TextDecoder();let rest="";
 try{while(true){
  const {value,done}=await reader.read();rest+=done?decoder.decode():decoder.decode(value,{stream:true});
  const lines=rest.split("\n");rest=lines.pop()!;
  for(const line of lines)if(line.startsWith("data: "))try{yield JSON.parse(line.slice(6)) as Part}catch{/* not one of ours */}
  if(done)return;
 }}finally{await reader.cancel().catch(()=>{})}
}
