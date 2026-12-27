/** Public canonical site URL. Configure at build time for another host. */
const fallback="https://dust-browser.vercel.app";
export function siteOrigin(){try{const url=new URL(process.env.DUST_SITE_URL||(process.env.VERCEL_PROJECT_PRODUCTION_URL?"https://"+process.env.VERCEL_PROJECT_PRODUCTION_URL:fallback));return url.protocol==="https:"||url.protocol==="http:"?url.origin:fallback}catch{return fallback}}
