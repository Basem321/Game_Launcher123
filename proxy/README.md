# Media Proxy (optional Cloudflare Worker)

Deploys a small Cloudflare Worker that holds the IGDB and SteamGridDB API
keys server-side so end users need **no API keys at all**. The launcher only
reads the **Base URL** from Settings → *Media Proxy URL* (empty = disabled).

Files:

- `worker.js` — the Worker (`GET /health`, `GET /resolve?name=...&candidates=...`).
- `wrangler.toml` — Worker name, entry point, compatibility date.
- `deploy.ps1` — deploys the Worker and uploads secrets from environment
  variables without printing or writing them.

## One-time setup

```powershell
npm install -g wrangler
wrangler login
$env:IGDB_CLIENT_ID = '<your key>'
$env:IGDB_CLIENT_SECRET = '<your key>'
$env:STEAMGRIDDB_API_KEY = '<your key>'
# Optional: require X-Radial-Token from the launcher
$env:RADIAL_PROXY_TOKEN = '<random token>'
powershell -ExecutionPolicy Bypass -File .\proxy\deploy.ps1
```

Equivalent manual steps:

```bash
cd proxy
wrangler deploy
wrangler secret put IGDB_CLIENT_ID
wrangler secret put IGDB_CLIENT_SECRET
wrangler secret put STEAMGRIDDB_API_KEY
wrangler secret put RADIAL_PROXY_TOKEN   # optional
```

Secrets live only in Cloudflare Worker Secrets — never in the repository, the
Worker source, or the launcher binary. The deploy script pipes them to
`wrangler secret put` on stdin and never echoes them.

## Point the launcher at it

- Settings → **Media Proxy URL**: `https://radial-launcher-media.<subdomain>.workers.dev`
  (the launcher trims a trailing slash and accepts `http://` only for local
  testing; use `https://` for a deployed Worker).
- If you set `RADIAL_PROXY_TOKEN`, also enter the same token in the launcher's
  Media Proxy token field; the launcher sends it as `X-Radial-Token`.
- Installer placeholder: `installer\install.ps1 -MediaProxyUrl '<url>'`
  preconfigures the value in the target user's `settings.json` for new
  installs. The default is empty, so nothing is preconfigured unless you pass
  it after deploying your own Worker.

## What the Worker does

- **Keys** stay server-side; the response shape matches the launcher's media
  resolver (`found`, `title`, `genre`, `description`, `logoUrl`, `coverUrl`,
  `posterUrl`, `video`, `backgroundCandidates`).
- **Cache:** 24 h Cache API entry per normalized name + candidate set (only
  for `found: true` results). IGDB OAuth tokens are cached privately.
- **Rate limit:** fixed-window per IP, 60 requests / 10 minutes by default
  (`RATE_LIMIT` / `RATE_WINDOW_MS` in `worker.js`). Cache API counters are
  per-PoP and not atomic — set `RADIAL_PROXY_TOKEN` as the primary abuse
  control for a public deployment.
- **Errors:** `401` for a wrong/missing token, `429` for rate limiting, and
  `{ "found": false }` when nothing matches; the launcher treats all of these
  as non-fatal and continues its local fallback chain.
- **No wildcard CORS:** the launcher is a native HTTP client; browsers cannot
  spend this deployment's quota.

## Placeholder policy

`proxy/wrangler.toml` deploys under `radial-launcher-media` in **your own**
Cloudflare account; the repository never ships a live proxy URL. Deploying the
Worker and storing keys is an owner action (see `docs/LIVE_CHECKLIST.md`).
