# Dust administration and content API

## Neon and Better Auth setup

No database, admin email, or default credentials are provisioned by source code. The admin fails closed until configured. Create a PostgreSQL project in Neon (development branch first), copy its connection string to your private .env.local, and set BETTER_AUTH_URL to the exact origin. With the hosted site set the same origin and server-only secrets in the hosting environment; never share the database credentials in source or chat. Generate a strong Better Auth secret locally (see .env.example).

```sh
npm ci
npm run db:migrate
npm run db:seed
npm run admin:create
npm run dev
```

Before running admin:create, set DUST_ADMIN_EMAIL, DUST_ADMIN_PASSWORD (minimum 12 characters, use a strong unique password) and optionally DUST_ADMIN_NAME only in the local private environment. The script creates a credential account and admin role in one Neon transaction, with Better Auth's password hashing. It never overwrites an existing user; remove the password from the environment afterwards. There is no public signup or default admin. Rotate credentials and revoke sessions in the database if necessary. The hosted application needs DATABASE_URL, BETTER_AUTH_SECRET and BETTER_AUTH_URL, not DUST_ADMIN_PASSWORD. Apply the committed PostgreSQL migrations from your local machine before activating the production variables. Use a dedicated Neon database or branch; inspect migrations before applying to an existing database.

Visit /admin to sign in. Overview shows counts for articles and announcements. Blog and Release notes support localized editing, drafts, publishing, archiving and draft deletion. Complete all three languages before saving. Admin support inbox shows reports and can mark them open, reviewing or resolved. Reports are optional and explicitly submitted; local save/copy still works. Contact email and requested diagnostic fields are optional. Operational policy: review retention, remove old support reports and support_limits entries periodically, and do not collect secrets or browsing data.

## APIs
Public (only published entries):
- GET /api/v1/content/posts
- GET /api/v1/content/posts/:slug
- GET /api/v1/content/releases (editorial metadata only)
- POST /api/v1/content/support (explicit consent, same origin, input limits, rate limiting)

Admin (server-side session, role revalidated against DB, no-store, mutation origin checks):
- GET /api/admin/session
- GET/POST/PATCH/DELETE /api/admin/posts
- GET/POST/PATCH/DELETE /api/admin/releases
- GET/PATCH /api/admin/tickets
- POST /api/auth/sign-in/email
- POST /api/auth/sign-out
- GET /api/auth/get-session

For post/release creation use {"data":{...}}. Updates use {"id":"uuid","revision":1,"data":{...}}. Delete uses {"id":"uuid","revision":1} and only deletes drafts. For tickets PATCH accepts {"id":"uuid","status":"reviewing"}. 409 indicates a conflict, stale revision or duplicate slug/version.

Security: administrator accounts are provisioned offline; sign-up routes are blocked even before database availability; no public content mutation; Better Auth secure cookies (HTTPS) and persistent database-backed rate limiting; all private APIs no-store. Rendered content is text, not arbitrary HTML. Never include a signing private key in this application. A CMS release note cannot advertise an installable update. The separate signed manifest remains authoritative for /api/v1/updates/check and /manifest. Need both DUST_UPDATE_MANIFEST_URL and DUST_UPDATE_PUBLIC_KEY and actual signed artifacts to enable desktop updates.

## Hosting limitations
The native Next.js build includes real API handlers. ChatGPT Sites exports static pages and runs the same APIs in its edge Worker; the Worker resolves published articles at /blog/:slug with canonical metadata, validates publication status and expands the sitemap from the current published CMS records. Legacy query-string article URLs redirect to the clean path. Static articles are a fallback exclusively when DATABASE_URL has not been configured; seed them before switching to database-backed content. Database errors do not expose drafts or pretend persistence. Live database/auth testing requires actual Neon credentials. The admin setup screen is intentionally inaccessible until configured.

## Research references
- Neon Next.js and Drizzle HTTP driver: https://neon.com/docs/get-started/full-backend-quickstart
- Better Auth Cloudflare runtime guidance: https://better-auth.com/docs/guides/cloudflare
- Better Auth Drizzle adapter: https://better-auth.com/docs/adapters/drizzle
- Better Auth rate limiting: https://better-auth.com/docs/concepts/rate-limit
- Chrome release notes patterns: https://developer.chrome.com/blog/

### Rotate an administrator password
Set `DUST_ADMIN_EMAIL` to an existing administrator and `DUST_ADMIN_PASSWORD` to a new strong password in the local private environment, then run `npm run admin:rotate-password`. This changes the credential and invalidates prior sessions without creating a user or granting roles. Remove the temporary password variable afterward. The migration command uses Neon's HTTP driver and commits each pending migration atomically. If you rotate the Neon database credential, replace the hosted `DATABASE_URL` secret and redeploy as well.

### Privacy-preserving product metrics
Run `npm run db:migrate` for daily_metrics. Admin GET /api/admin/metrics?days=7|30|90 returns aggregate UTC-day counts and platform/channel summaries only. Requests to /api/v1/downloads/start select a real catalog artifact and redirect; counts describe redirects, not completed downloads, and are skipped for DNT/GPC, opt-out and prefetch. POST /api/v1/metrics/report accepts only opted-in native success reports as documented in desktop-integration.md. No analytics cookies, IP, UA, fingerprint, user IDs, raw records or browsing history in the analytics table. Daily buckets have a 90-day retention during active traffic; periodically purge old buckets if the service is inactive. Hosting/security logs and support data are separate. Counts are self-reported events, not unique users. The dashboard does not invent data or suggest that an unsigned update is available.

Articles use /blog/:slug, with the former query-string route redirected by Sites. Published dynamic articles resolve through the Worker; draft and archived articles return 404. The native Next.js route also supports new published slugs.
- GET /api/admin/problems

## Problem reports from Dust
Dust sends one short report when it stops, freezes, starts slowly, or when its engine or own pages fail. `POST /api/v1/problems` accepts only the fields in `src/server/problems.ts` and refuses anything else. Equal reports of a day are one row in `problem_reports` with a count; rows older than 90 days are removed. The admin section "Dust's problems" shows them, most frequent first. No website, name, file or identifier is in them, and people can turn them off in Dust under Privacy.
