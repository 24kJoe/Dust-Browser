import hosted from "./hosted-releases.json";
/** The releases that this website carries itself. Pages show them at once, before the full list has arrived. */
export const firstReleases=hosted.filter(r=>r.files.length).map(r=>({version:r.version,channel:r.channel,title:"Dust "+r.version,publishedAt:r.publishedAt,notes:r.notes,url:"/releases",assets:r.files.map(f=>({...f,url:"/downloads/"+r.version+"/"+f.name}))}));
