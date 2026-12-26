# MCHOSE Control — WebHID Diagnostics

A browser companion to [MCHOSE Control](../../README.md). It mirrors the desktop
app's Soft Studio layout and lets you inspect a wired or 2.4 GHz MCHOSE keyboard
using **fixed allowlisted WebHID requests**, plus a **guarded lighting-effect
switch** with readback verification and automatic restore when you answer **No**.
Brightness, colors, key remapping, macros, and all other settings stay read-only.

- Repository: <https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control>
- Latest desktop release: <https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest>

## Scope and safety boundaries

- **Narrow write allowlist.** Read requests stay locked behind fixed read-only
  allowlists. The only write allowed in the browser is writing the 128-byte
  performance block (`command 0x04`) to switch lighting effect (modifying only
  `lightType` and `lightMode`) or to restore the captured original block:
  - USB-C wired (`258A:010C`, usage page `FF00`): fixed feature-report read headers
    for battery (`0x87`), performance (`0x84`), lighting colors (`0x8a`), key layers
    (`0x83` layers 0–2), per-key RGB (`0x86`), and the M HUB macro-count read (`0x82`),
    plus guarded performance-block writes (`0x04`, report ID `0x06`/`0x09`).
  - 2.4 GHz receiver (`41E4:2001`, usage page `FF02`, usage `0002`): fixed 19-byte
    read requests sent on output report `0x13` — model signature (`0x05`), battery
    (`0x4a`), performance (`0x44`), lighting colors (`0x49`), key layers (`0x41`
    layers 0–2), per-key RGB (`0x42`), and the macro directory (`0x43` page 0) —
    plus guarded ACK'd performance-block writes (`0x04`, 10 packets).
- **Lighting-effect check (Option A consent).** Switching an effect reads the live
  performance block, writes only `lightType` and `lightMode`, verifies the full
  readback, and asks **Did the lighting visibly change?** Answering **No** restores
  and verifies the previous performance block. After **Yes**, **No**, or a failed
  write/readback, a follow-up prompt offers **Send report** so you can explicitly
  share that result. Nothing is uploaded automatically, and choosing **Don't share
  my data** hides the Send button.
- **No Bluetooth.** The desktop app disables Bluetooth configuration because BLE
  vendor replies drop most packets and can lag typing. This browser tool supports
  only USB-C wired and 2.4 GHz receiver transports.
- **Macro privacy.** Only the macro directory is parsed to report how many stored
  macros exist. Macro names, key sequences, timings, and raw table bytes are never
  retained, displayed, or included in shared reports.
- **No serial numbers, keystrokes, or raw dumps.** The shareable report contains
  only bounded probe metadata, model resolution, decoded snapshot summaries, and
  (when you test an effect) the compact lighting-effect check result.
- **Clear boundary notice.** A notice at the top of every page states that only
  lighting effects can be changed here and everything else is read-only. On the
  Key Mapping, Macros, Performance, and Profiles pages (and brightness/color/RGB
  controls on Lighting), write actions are rendered disabled.

### Hardware verification boundary

The model registry contains 18 entries derived from the vendored schema in
`assets/models.json` and `assets/wireless_signatures.json` (the same data used by
`src/model_data.rs` in the desktop app). **Only G75 Pro has live hardware
verification in this project.** The other 17 models are schema-derived and labeled
unverified in the UI; their read lengths, offsets, and decoded values have not been
tested on physical hardware. Unmatched wired product strings or wireless signatures
fall back to the G75 Pro profile and are labeled unverified fallbacks.

## Requirements

- Node.js 22+ and npm
- Python 3 to regenerate model data
- A desktop Chromium browser (Chrome, Edge, Opera, or Chromium) for WebHID
  - WebHID requires a secure context: HTTPS or `http://localhost`
- Optional collector deployment: Cloudflare account with Workers and D1

## Development

```sh
cd site
npm install
npm run dev        # Vite dev server on http://localhost:5173
npm run typecheck  # App + Worker TypeScript checks
npm test           # Vitest suite across protocol, lighting mode, report, UI, and Worker
npm run build      # Production static build in site/dist
npm run preview    # Preview the built static site
```

Model metadata is generated, not hand-edited:

```sh
# from the repository root
python3 site/scripts/generate-web-data.py
```

This reads `assets/models.json` and `assets/wireless_signatures.json` and rewrites
`site/src/data/models.generated.ts` using the same schema helpers as the Rust app's
model generator (`scripts/generate_models.py`).

### Browser usage

1. Open the site in a Chromium browser over HTTPS or localhost.
   - On an unsupported browser (Zen, Firefox, Safari) or an insecure address, a
     clear **Browser not supported** dialog explains why WebHID is unavailable and
     which browsers work, while the read-only preview stays inspectable.
   - On first load, a **Privacy &amp; data** dialog explains what is and is never
     collected, whether a collector is configured, and offers **Don&rsquo;t share my
     data** (sharing off) or **Allow manual sharing**. The choice is remembered in
     this browser under `mchose-control.webhid.privacy.v1` and can be changed
     anytime from **Privacy &amp; data** in the footer.
2. Choose **Connect keyboard** and grant WebHID access to a supported wired or
   2.4 GHz receiver device.
3. Choose **Read keyboard** to run the read-only check. The Report
   page opens with the Share card at the top, followed by each check and its
   simple summary, with buttons to copy or download the report. Once a report
   exists, a **Share report** shortcut also appears in the header on every page
   and jumps straight to the consent box.
4. Sharing is off unless a sharing service endpoint is configured, you tick the
   consent checkbox yourself, and you press **Share report**.

Without a connected keyboard, the app still lets you inspect the reference pages
and read-only UI offline. The footer and header chips reflect the actual connection
and snapshot state.

## Configuration

Runtime configuration lives in `site/public/config.js` (copied to `dist/config.js`
unchanged). It contains no secrets:

```js
window.MCHOSE_DIAGNOSTICS_CONFIG = {
  endpoint: "", // e.g. "https://mchose-diagnostics-collector.example.workers.dev"
};
```

- **Empty `endpoint` (default):** local-only mode. Reading, Copy report, and
  Download report work, while the Share card explains that sharing is unavailable.
- **Configured `endpoint`:** enables the explicit-consent Share button. Provide the
  Worker base URL without `/v1/reports`; the client appends that path. The endpoint
  must use `https://`; plain `http://` is accepted only for loopback hosts
  (`localhost`, `127.0.0.1`, `[::1]`) so local Worker development still works.

## Deploying the static site

### Vercel (recommended)

The root `vercel.json` builds the Vite site under `site/` and publishes
`site/dist` at the domain root:

1. Push this branch into the GitHub repository's `main` branch.
2. In Vercel, choose **Add New → Project** and import the GitHub repository.
   Keep the project root as the repository root; `vercel.json` runs `npm ci` and
   `npm run build` inside `site/`. No environment variables are required.
3. Deploy. Vercel publishes the production deployment from `main` and gives
   branches/PRs preview URLs. The default project URL is
   `https://<project-name>.vercel.app` when that name is available. Add a custom
   domain under **Project Settings → Domains** if you want a different address.
4. If the GitHub repository is later moved or renamed, set the Vercel environment
   variable `VITE_REPOSITORY_URL` to the new repository URL so the Source and
   desktop-download links stay accurate. Otherwise the existing repository URL is
   used.

`vercel.json` also adds production response headers that a static meta tag cannot
express: a full CSP with `frame-ancestors 'none'` (and no localhost development
connects), `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`,
`Referrer-Policy: no-referrer`, and HSTS. It caches hashed `/assets/*` files
immutably and marks `/config.js` as revalidated so runtime config updates apply.

### GitHub Pages (alternative)

The build is still a plain static bundle in `site/dist`. For a GitHub Pages
project site (`<owner>/Mchose-Control`), set `BASE_PATH` to the repository name:

```sh
cd site
BASE_PATH=/Mchose-Control/ npm run build
```

For a root-hosted GitHub Pages user/organization site
(`<owner>/<owner>.github.io`), run `npm run build` with no `BASE_PATH` override.
GitHub Pages does not allow custom response headers, so the stronger security
headers in `vercel.json` apply only on Vercel or another header-capable host. Any
static host works too: upload the contents of `site/dist` and keep `config.js`
alongside `index.html`.

### Browser security headers

`index.html` includes a restrictive `Content-Security-Policy` meta tag
(`script-src 'self'`, `object-src 'none'`, `base-uri 'none'`, `form-action 'none'`,
and `connect-src` limited to the site itself, HTTPS collector endpoints, and
loopback addresses for local development) plus `Referrer-Policy: no-referrer` via
meta. The inline `style` attributes used by the UI require
`style-src 'unsafe-inline'`.

Meta-tag CSP cannot express `frame-ancestors`. GitHub Pages does not allow custom
response headers; if you host `site/dist` behind a CDN or server that does, add
headers for `Content-Security-Policy: frame-ancestors 'none'`, `X-Frame-Options:
DENY`, `X-Content-Type-Options: nosniff`, and HSTS. Keep the static site and the
optional collector on HTTPS.

## Optional diagnostics collector

The optional collector is a minimal Cloudflare Worker backed by D1. It only stores
schema-validated reports that a user explicitly chose to submit.

### What it accepts

- `GET /health` — returns `{ ok, service, schemaVersion, storage }`
- `POST /v1/reports` — JSON body (`Content-Type: application/json`) matching
  `site/shared/report.ts` schema v2:
  - Maximum body size: **16 KiB** (body read is bounded; oversized bodies return
    `413`)
  - Exact field allowlist; unknown or malformed fields return `400` with validation
    errors
  - Stored fields: generated report ID, received timestamp, salted IP hash, schema
    version, site version, overall status, transport, model ID, verified flag, and
    the validated report JSON (including `lightType`/`isCustom`/`effectSupported`
    and any optional `lightingModeTest` result)
  - Successful response: `201 { ok: true, id, receivedAt }`

Existing D1 tables need no migration when upgrading from schema v1 to v2. Query
lighting-effect check results directly with `json_extract`:

```sh
cd site/worker
npx wrangler d1 execute mchose_diagnostics --remote --command "SELECT received_at, transport, model_id, model_verified, json_extract(payload_json, '$.lightingModeTest.fromMode') AS from_mode, json_extract(payload_json, '$.lightingModeTest.toMode') AS to_mode, json_extract(payload_json, '$.lightingModeTest.answer') AS answer, json_extract(payload_json, '$.lightingModeTest.restoreVerified') AS restored FROM reports WHERE json_extract(payload_json, '$.lightingModeTest') IS NOT NULL ORDER BY received_at DESC LIMIT 20;"
```
- Browser CORS is restricted to the configured site origin(s) (`SITE_ORIGIN` and
  optional comma-separated `ALLOWED_ORIGINS`). Allowed origins receive matching CORS
  headers; other origins receive `403`.
- Rate limiting defaults to **8 accepted reports per hashed client IP per hour**,
  configured by `RATE_LIMIT_MAX` and `RATE_LIMIT_WINDOW_SECONDS`. The count and
  insert run in one conditional D1 `INSERT ... SELECT ... WHERE` statement, so a
  concurrent burst cannot pass the check before a write is visible. Rate-limited
  requests return `429` with `Retry-After: <window seconds>`.
- The client IP is read **only** from `CF-Connecting-IP` (set and overwritten by
  Cloudflare at the edge); client-supplied `X-Forwarded-For` and similar headers are
  ignored so they cannot rotate rate-limit buckets. Requests without that header
  share one `unknown` bucket. The address is hashed with SHA-256 using the required
  `IP_HASH_SALT` Worker secret for rate limiting only. There is no built-in fallback
  salt: if the secret is missing or blank, report submissions fail closed with
  `503`. Raw IPs are never written to D1. Infrastructure logs may still record
  connecting IP addresses.

### Deploy the Worker

```sh
cd site/worker
npm install -g wrangler        # or use npx wrangler
wrangler login

# Create a D1 database and copy the database_id into wrangler.toml
wrangler d1 create mchose_diagnostics

cp wrangler.toml.example wrangler.toml
# Edit wrangler.toml:
#   - database_id = "<your D1 database id>"
#   - SITE_ORIGIN = "https://<your-account>.github.io"
#   - optionally ALLOWED_ORIGINS / RATE_LIMIT_MAX / RATE_LIMIT_WINDOW_SECONDS

# Apply the schema (remote D1)
wrangler d1 execute mchose_diagnostics --remote --file=schema.sql

wrangler deploy

# Required: set the IP hash salt as a Worker secret (reports return 503 until set).
# Use any long random value, for example: openssl rand -hex 32
wrangler secret put IP_HASH_SALT
```

`site/worker/wrangler.toml` and `.dev.vars` are gitignored; never commit real
configuration secrets or credentials.

For local Worker development:

```sh
cd site/worker
wrangler d1 create mchose_diagnostics_local   # or reuse an existing D1 binding
# configure wrangler.toml for local dev, then:
wrangler d1 execute mchose_diagnostics --local --file=schema.sql
# add a gitignored .dev.vars file containing: IP_HASH_SALT=local-dev-salt
wrangler dev
```

Then set `site/public/config.js` `endpoint` to the local Worker URL and run the
Vite dev server. For CORS in local testing, set `ALLOWED_ORIGINS` to include
`http://localhost:5173` (or the origin shown by Vite).

### Privacy disclosure

The Report page lists collected and never-collected fields visibly before the
consent checkbox. Nothing is submitted automatically. Choosing **Don&rsquo;t share my
data** in the first-load or footer dialog turns sharing off for this browser and
hides the Share button; local Copy report and Download JSON remain available.

- **Collected when you choose to share:** schema/site version, generated timestamp,
  browser family and major version, OS family, transport, overall pass/partial/fail
  status, resolved model metadata (ID, display name, verified flag, detection method
  and signature prefix if wireless), per-probe metadata (fixed command label, status,
  byte/packet counts, attempts, elapsed time, bounded error text), and decoded
  snapshot summaries (battery raw/status and charging/full booleans; performance
  effect/mode/brightness/speed/polling/latency/Windows-lock/sleep/mac-mode values;
  per-mode lighting color values; key-layer populated counts and physical A record
  slots; per-key RGB non-zero count and first few non-zero LED values; macro entry
  count only).
- **Never collected:** serial numbers, keyboard input/keystrokes, macro names, macro
  key sequences/events, raw protocol blocks, raw macro tables, page contents, or
  credentials.

## Tests

`npm test` runs Vitest suites for:

- Receiver report `0x13` framing, checksum, packet parsing, assembling, conflicts,
  retry/merge behavior, read-request allowlist validation, and guarded `0x04`
  performance-block write framing/ACK retries
- Wired feature-report framing, echo/stale validation, stable-read requirements,
  read-request allowlist validation, and guarded `0x04` performance-block writes
- Guarded lighting-mode switching, mutation allowlist (`lightType`/`lightMode` only),
  write-gap enforcement, readback-failure rollback, and restore verification
- Model signature and product-string resolution, generated registry invariants,
  performance/battery/lighting decoders and capability tables
- Macro table directory validation and privacy-preserving entry counts
- Shared report schema validation/rejection and report construction
- WebHID transport wrapper read guards and runner flow using fake transports
- Share client error/consent/endpoint behavior (including HTTPS-only endpoints
  outside loopback)
- Static document security meta tags (CSP and referrer policy)
- Browser-support and privacy dialog sequencing, preference persistence, safe
  storage fallback, and rendered disclosure copy
- Worker handler: CORS, method/content-type/size limits, fail-closed salt
  requirement, spoof-resistant client-IP handling, atomic D1 rate limiting, valid
  and invalid report storage, and D1-backed storage behavior

These tests do not claim physical hardware validation; live hardware verification is
documented separately in the repository root [`AGENTS.md`](../../AGENTS.md) and
`research/` notes.

## Design parity

The UI mirrors the desktop app's Soft Studio shell and pages:

- 248 px white sidebar with the MCHOSE logo, identity card, and grouped navigation
- Workspace header with page title/description and right-aligned state chips/actions
- Pale `#EEF0F4` canvas, white rounded cards, shared CSS theme tokens with no
  hardcoded colors in page modules
- Matching Device, Key Mapping, Lighting, Macros, Performance, and Profiles layouts
  plus a dedicated Report diagnostics page
- Offline preview defaults match the app's inspection layouts while clearly showing
  when the keyboard is not connected or a setting is read-only
