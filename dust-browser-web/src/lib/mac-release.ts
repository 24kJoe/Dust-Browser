import data from "./mac-release.json";
/** The Mac's installer. It is too large for this site and lies at GitHub. It is kept apart from hosted-releases.json, because that list is what Dust on Windows updates from. Written by `node shipping/mac-site.mjs`; null while there is none. */
export type MacRelease={version:string;test:boolean;publishedAt:string;name:string;url:string;size:number;sha256:string};
export const macRelease=data as MacRelease|null;
export const macDownload="/api/v1/downloads/mac";
