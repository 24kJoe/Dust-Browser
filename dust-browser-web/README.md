# Dust official website

Next.js 16.5 App Router, React 19, TypeScript, Tailwind 4. Neon Postgres (Drizzle HTTP) and Better Auth for accounts and administration, an assistant that asks free AI services, multilingual CMS, and optional support inbox. No unused AI or social-engine SDKs. English, Arabic and Spanish with RTL and persistent light/dark preferences.

## Run
```sh
npm ci
npm run dev
npm run check
```
Copy .env.example to .env.local to configure Neon, Better Auth, and optionally the signed update service. Follow [the administration setup guide](docs/admin-setup.md) for migrations, seeding and creating the first administrator.

## Production
```sh
npm run build
npm start
```
The Sites-specific build uses `npm run build:site` to export the Next.js pages, then bundles an edge Worker serving them and the shared dynamic API. The normal Next.js production build includes dynamic route handlers directly.

## Vercel
The site is an ordinary Next.js project there. From this folder: `vercel login`, `vercel link`, then `vercel --prod`. The installer goes along as a file in `public/downloads`; `.env` files stay behind.

Set these in the project's settings, for Production: `DUST_SITE_URL` and `BETTER_AUTH_URL` (both the public address, `https://…`), `DATABASE_URL`, `BETTER_AUTH_SECRET`. For signing in with Google or GitHub, the assistant and uploaded pictures, add the values listed in `.env.example`. Without the last three the pages, downloads and updates still work; the admin area, the report form and Dust's own problem reports do not. Run `npm run db:migrate` once from this computer before the first deploy.

Dust asks the address that it was built with for updates: `SITE` in `crates/browser/src/update.rs`, or `DUST_SITE` while building. Build the release after the address is settled.

## API
- POST /api/v1/problems (Dust's own short reports about crashes and slowness; see docs/admin-setup.md)
- GET /api/v1/health
- GET /api/v1/releases
- GET /api/v1/releases/latest
- GET /api/v1/releases/{version}
- GET /api/v1/downloads
- GET /api/v1/changelog
- GET /api/v1/compatibility
- GET /api/v1/updates/check?version=0.9.0&platform=windows&arch=x64&channel=stable
- GET /api/v1/updates/manifest
- GET /api/v1/updates/feed (what an installed Dust reads)
- GET /api/v1/downloads/start?version=…&channel=…&asset=… (saves the installer)
- GET /api/v1/downloads/mac (saves the newest Dust-mac.dmg, which lies at GitHub Releases)

Installers live in `public/downloads` and are listed in `src/lib/hosted-releases.json`. Don't edit these by hand: `node shipping/site.mjs` in the browser project checks the signature and writes them. The Mac's installer is too large for that. It is published at GitHub under a tag like `mac-v0.15.2`, and `node shipping/mac-site.mjs` writes `src/lib/mac-release.json` after checking the published file. Without that file's contents (`null`) the site speaks of Windows only.

See docs/admin-setup.md for content, support and admin API endpoints. See docs/desktop-integration.md, docs/research.md and docs/site-audit.md. Custom website controls live in `src/components/ui`, using semantic HTML and accessible keyboard interactions. The pictures in `public/shots` are of the real program. User-facing planned features are explicitly distinguished from existing behavior. Formal privacy and terms need owner review.

## Search, sharing and languages

- `src/lib/seo.ts` is the one place for titles, descriptions, canonical and language addresses, share pictures, structured data, the sitemap, `robots.txt` and `llms.txt`. To add a page, add its address there and its content in `src/components/pages.tsx`.
- English lives at `/help`, Arabic at `/ar/help`, Spanish at `/es/help`. Use the `Link` from `src/components/site-context.tsx`; it keeps the language.
- `src/lib/faq.ts` has the questions shown on the homepage, `/faq` and `/download`.
- After changing a title, draw the share pictures and icons again with `node --import tsx scripts/share-pictures.mjs` (needs Microsoft Edge).
- `tests/seo.test.ts` checks that every page has its own title and description in all three languages.
