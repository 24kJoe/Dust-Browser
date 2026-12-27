# Desktop integration

The desktop browser currently uses Rust and WebView2 (see the source repository). This website does not modify the desktop repository or install updates.

Call GET /api/v1/updates/check?version=0.9.0&platform=windows&arch=x64&channel=stable. Invalid requests return 400. A 503 UPDATES_NOT_CONFIGURED is an expected safe state until release infrastructure is configured. Never treat 503 as an update; never download or execute files from unauthenticated metadata.

A successful response includes currentVersion, available, update, manifest, expiresAt and sequence. The manifest is an envelope: payload is base64 of the exact UTF-8 JSON signed by the release publisher, signature is its base64 Ed25519 signature. The public key configured at the website is SPKI DER base64. Desktop must pin its own independently provisioned trust roots, verify the signed bytes and expiry independently, reject rollback/replay via persistent trusted metadata state, validate OS and architecture, check SHA-256 and byte count, verify Windows Authenticode, and install atomically with recovery. Do not use the website's response alone as authority. Adopt a maintained TUF implementation and a key rotation strategy before enabling automatic installation.

Payload schema: {schema:1,sequence: integer,expiresAt: ISO UTC datetime,artifacts:[{version,platform,arch,channel,url,sha256,size,publishedAt,notesUrl?}]}. Only GitHub release URLs belonging to the configured repository are accepted. Channels are stable, beta, nightly. Check with an explicit user request and with bounded randomized periodic polling and offline backoff. No history, credentials, profiles, extensions, or cookies are necessary.

The website never handles private signing keys. Generate and sign release metadata in a protected CI pipeline; publish only verified artifacts. Configure public key and manifest URL once available. Full TUF, signed Windows installer, trusted OS publisher identity, key rotation, rollback protection and installer lifecycle require implementation and validation on Windows.

## Closed-source distribution
Public-facing links no longer direct to source or public issue trackers. The site reads **publicly published** release metadata without a private-repository credential. For closed-source delivery, publish installers only to a distribution origin, set `DUST_DOWNLOAD_ORIGIN` to that HTTPS origin, and configure the existing Ed25519-signed `DUST_UPDATE_MANIFEST_URL` and `DUST_UPDATE_PUBLIC_KEY`. The verified manifest becomes the authoritative catalog; a failed, expired or untrusted manifest never falls back to a different release feed. Optional artifact metadata (`name`, `title`, `notes`) is included in the signature. No private GitHub token is exposed or used by the public release endpoint.

`GET /api/v1/product` contains the development snapshot reviewed on 2026-12-26 (0.9.0). It is distinct from published releases, and is not proof of an installed or downloadable version. The three site languages and selected UI glyphs are aligned with the desktop project. User-agent operating system/browser and architecture detection is advisory and local; no website can read arbitrary local Rust app data or determine its installed version unless Dust exposes that signal (e.g. its UA brand or a deliberate native integration).

Support reports download locally; configure a dedicated support endpoint or inbox before offering actual delivery.

## Anonymous product metrics (optional native integration)
The admin dashboard uses daily aggregate counters, not unique people. The website counts validated installer redirects, honoring GPC, DNT and the local opt-out at /privacy. It does not claim that the redirect completed a download.

For the Rust client or installer, expose an **off by default** setting such as "Share anonymous product metrics". Only while the user opts in, send a POST to `/api/v1/metrics/report` with `Content-Type: application/json` and `X-Dust-Metrics: 1` after a verified successful download, installation or update. Example:
```json
{"event":"update_completed","platform":"windows","channel":"stable"}
```
Accepted events: download_completed, install_completed, update_completed. Platform: windows, macos, linux, unknown; channel: stable, beta, nightly, unknown. Do not include versions, IDs, URLs, emails, cookies, IPs or detailed device information. Respect disabling the setting immediately. Do not retry repeatedly on network errors or send events before completion. Add the opt-in header to the existing signed update check request to count successful authenticated checks and offers; without it the check still works and is not measured. Never use metric success/failure to decide whether the signed update is valid. Counts are aggregate/self-reported and not proof of unique people or installs. Server maintains only the UTC day/event/platform/channel/count buckets and removes data older than 90 days during activity. Hosting and artifact provider logs are separate. No third-party analytics SDKs.

The native browser code is a separate project and is not changed here. Completion/installation reports will remain zero until the native client implements the above opt-in contract and users send events.
