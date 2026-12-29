import type { NextConfig } from "next";
// The pages are made ahead and carry small scripts of their own, so inline scripts stay allowed. Everything from another address is refused.
const policy=["default-src 'self'","script-src 'self' 'unsafe-inline'"+(process.env.NODE_ENV==="development"?" 'unsafe-eval'":""),"style-src 'self' 'unsafe-inline'","img-src 'self' data: blob:","font-src 'self'","connect-src 'self'","object-src 'none'","base-uri 'self'","form-action 'self'","frame-src 'none'","frame-ancestors 'none'"].join("; ");
const security=Object.entries({"X-Content-Type-Options":"nosniff","Referrer-Policy":"strict-origin-when-cross-origin","X-Frame-Options":"DENY","Content-Security-Policy":policy,"Cross-Origin-Opener-Policy":"same-origin","X-Permitted-Cross-Domain-Policies":"none","Permissions-Policy":"camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), bluetooth=()","Strict-Transport-Security":"max-age=63072000; includeSubDomains"}).map(([key,value])=>({key,value}));
const nextConfig: NextConfig = {
  poweredByHeader: false,
  // Each language has its own root layout, so an unknown address needs a page of its own.
  experimental: {globalNotFound: true},
  images: {unoptimized: true},
  ...(process.env.DUST_SITE_EXPORT === "1" ? {output: "export", trailingSlash: true} : {
    // The assistant lives in Dust. Its page here became an article.
    redirects: async () => ["", "/ar", "/es"].map(l => ({source: l + "/assistant", destination: l + "/blog/the-assistant-in-dust", permanent: true})),
    headers: async () => [{source: "/:path*", headers: security}, {source: "/admin/:path*", headers: [{key: "X-Robots-Tag", value: "noindex, nofollow"}, {key: "Cache-Control", value: "private, no-store"}]}, {source: "/:folder(fonts|shots|scenes|share)/:file*", headers: [{key: "Cache-Control", value: "public, max-age=604800, stale-while-revalidate=2592000"}]}, {source: "/downloads/:version/:file(.*\\.exe)", headers: [{key: "Content-Disposition", value: "attachment"}]}]}),
};
export default nextConfig;
