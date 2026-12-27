import type { NextConfig } from "next";
const security=Object.entries({"X-Content-Type-Options":"nosniff","Referrer-Policy":"strict-origin-when-cross-origin","X-Frame-Options":"SAMEORIGIN","Permissions-Policy":"camera=(), microphone=(), geolocation=()","Strict-Transport-Security":"max-age=31536000; includeSubDomains"}).map(([key,value])=>({key,value}));
const nextConfig: NextConfig = {
  poweredByHeader: false,
  // Each language has its own root layout, so an unknown address needs a page of its own.
  experimental: {globalNotFound: true},
  images: {unoptimized: true},
  ...(process.env.DUST_SITE_EXPORT === "1" ? {output: "export", trailingSlash: true} : {headers: async () => [{source: "/:path*", headers: security}, {source: "/:folder(fonts|shots|scenes|share)/:file*", headers: [{key: "Cache-Control", value: "public, max-age=604800, stale-while-revalidate=2592000"}]}, {source: "/downloads/:version/:file(.*\\.exe)", headers: [{key: "Content-Disposition", value: "attachment"}]}]}),
};
export default nextConfig;
