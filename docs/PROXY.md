# Media Proxy (optional Cloudflare Worker)

The proxy removes the need for end-user API keys. A small Cloudflare Worker
holds the IGDB and SteamGridDB keys as Worker Secrets and answers the
launcher with ready-to-use media metadata. The launcher only reads the
**Base URL** from Settings → *Media Proxy URL* (empty = disabled).

See `proxy/README.md` for the full setup and security notes.

## Contract

```
GET {base}/resolve?name={rawName}&candidates={urlencoded json array}
-> 200 { found, title, genre, description, logoUrl, coverUrl, posterUrl,
         video: { url, type, alternatives: [] },
         backgroundCandidates: [ { url, source, width, height, panoramic } ] }
```

- `found: false` means no match; the launcher continues its normal chain
  (local IGDB keys, Wikipedia, Steam, local artwork).
- `video.type` supports `youtube` (the `url` is a video id, not a full URL);
  `alternatives` are tried in order if the first one is not embeddable.
- `backgroundCandidates` are ordered by preference; the launcher checks
  dimensions (near 16:9, width ≥ 1600 preferred, below 1280 rejected) before
  picking one.
- `GET {base}/health` returns `{"ok":true}`.

## Deploying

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

`proxy/wrangler.toml` pins the Worker name (`radial-launcher-media`), entry
point (`worker.js`), and compatibility date. Manual equivalent:

```bash
cd proxy
wrangler deploy
wrangler secret put IGDB_CLIENT_ID
wrangler secret put IGDB_CLIENT_SECRET
wrangler secret put STEAMGRIDDB_API_KEY
wrangler secret put RADIAL_PROXY_TOKEN   # optional
```

The deploy script reads secrets only from environment variables and pipes
them to `wrangler secret put` on stdin; it never prints or writes them.

## Pointing the launcher at it

- Settings → **Media Proxy URL**: the deployed base URL
  (`https://radial-launcher-media.<subdomain>.workers.dev`). If you set
  `RADIAL_PROXY_TOKEN`, enter the same value in the launcher's Media Proxy
  token field; the launcher sends it as `X-Radial-Token`.
- Installer placeholder: `installer\install.ps1 -MediaProxyUrl '<url>'`
  merges `MediaProxyUrl` into the target user's
  `%APPDATA%\RadialLauncher\settings.json` for new installs. The default is
  empty and the repository ships no live proxy URL; the value is a
  documented placeholder you fill in after deploying your own Worker.

## Protections provided by the Worker

- **Keys:** stored only as Cloudflare Secrets — not in deployed code and not
  in the client.
- **Cache:** 24 h Cache API entry per game (keyed by normalized name plus
  candidate set) and a private cache for the IGDB token until shortly before
  it expires.
- **Rate limit per IP:** fixed 10-minute window / 60 requests (`RATE_LIMIT`
  and `RATE_WINDOW_MS` in `worker.js`). Cache API counters are per-PoP and
  non-atomic; `RADIAL_PROXY_TOKEN` is the primary abuse control for a public
  deployment.
- **Errors:** 401/403/429 are returned with the same categories the launcher
  shows in its key test and media report; they are never fatal to artwork
  resolution.
- **No wildcard CORS:** the launcher is a native HTTP client; browsers cannot
  spend this deployment's quota.

Deploying the Worker and storing keys is an owner action (see
`docs/LIVE_CHECKLIST.md`).
