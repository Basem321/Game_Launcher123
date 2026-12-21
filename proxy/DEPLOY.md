# Deploying the Radial media Worker

The Worker (`proxy/`) holds the three provider secrets and is the only place
they exist. The launcher ships with no secret: it only knows the public
Worker URL.

> **Status in the build environment (2026-12-21):** not deployed. `npx wrangler
> whoami` reported `You are not authenticated`, and `CLOUDFLARE_API_TOKEN` was
> not set. Every step below is the exact sequence the owner runs once; no key
> value is ever written to a file or printed.

## Prerequisites

- Node.js 20+ (uses built-in `fetch` and `node --test`).
- A Cloudflare account on the free plan. SQLite-backed Durable Objects, D1
  and KV are all available on the free plan.
- No Wrangler login is needed for the tests: `cd proxy && npm test` (or
  `node --test test/*.test.mjs`) uses mocks only.

## 1. Authenticate Wrangler

```powershell
cd proxy
npx wrangler whoami
# If not logged in, either open the browser flow:
npx wrangler login
# or use a scoped API token from the environment (never commit it):
$env:CLOUDFLARE_API_TOKEN = "<CLOUDFLARE_API_TOKEN>"
```

## 2. Create the D1 durable cache and apply the schema

```powershell
npx wrangler d1 create radial-media-cache
# Copy the printed database_id into proxy/wrangler.toml:
#   [[d1_databases]] database_id = "<D1_DATABASE_ID>"
npx wrangler d1 migrations apply radial-media-cache --remote
```

`migrations/0001_init.sql` creates `cache(key, kind, body, fetched_at,
expires_at)` plus the expiry index. D1 is used instead of KV for the durable
cache because the free plan allows only 1,000 KV writes per day.

## 3. Create the KV namespace (Twitch token cache only)

```powershell
npx wrangler kv namespace create TOKEN_KV
# Copy the printed id into proxy/wrangler.toml:
#   [[kv_namespaces]] id = "<KV_NAMESPACE_ID>"
```

KV only stores the short-lived Twitch app token (a few writes per day).

## 4. Set the three secrets through stdin

Disable shell history for this session first:

```powershell
Set-PSReadLineOption -HistorySaveStyle SaveNothing
```

```powershell
'<TWITCH_CLIENT_ID>' | npx wrangler secret put TWITCH_CLIENT_ID
'<TWITCH_CLIENT_SECRET>' | npx wrangler secret put TWITCH_CLIENT_SECRET
'<STEAMGRIDDB_API_KEY>' | npx wrangler secret put STEAMGRIDDB_API_KEY
```

Bash equivalent (avoids a trailing newline):

```bash
set +o history
printf '%s' '<TWITCH_CLIENT_ID>' | npx wrangler secret put TWITCH_CLIENT_ID
printf '%s' '<TWITCH_CLIENT_SECRET>' | npx wrangler secret put TWITCH_CLIENT_SECRET
printf '%s' '<STEAMGRIDDB_API_KEY>' | npx wrangler secret put STEAMGRIDDB_API_KEY
```

Never read a secret back. If `/v1/health` or `/v1/match` later reports an auth
error (`igdb_unconfigured`, `token_rejected`, `sgdb_rejected`), suspect a
trailing newline or space in a piped value: set that secret again with the
same command and do not echo the value.

## 5. Deploy and capture the public URL

```powershell
npx wrangler deploy
```

Wrangler prints the public URL, for example
`https://radial-media.<your-subdomain>.workers.dev`. That URL is public and is
safe to commit; the secrets are not.

## 6. Verify the live Worker

```powershell
$worker = "https://radial-media.<your-subdomain>.workers.dev"
Invoke-RestMethod "$worker/v1/health"
Invoke-RestMethod "$worker/v1/match?title=Portal%202&steam=620"
Invoke-RestMethod "$worker/v1/game/74"   # id returned by the match call
node proxy/smoke.mjs $worker --out smoke.json
```

`proxy/smoke.mjs` runs 60 neutral titles/Steam AppIDs in a cold pass and a
warm pass and prints JSON with status, latency, cache hit/miss and how many
games got metadata, portrait art and wide art. Paste the summary into
`docs/PROXY.md` under **Measured results** with the date.

## 7. Bake the public URL into the launcher (not a secret)

```powershell
# Compile-time default (recommended for releases):
powershell -ExecutionPolicy Bypass -File .\build.ps1 -MediaProxyUrl $worker

# Or, without rebuilding, per-user settings override:
#   %APPDATA%\RadialLauncher\settings.json -> "MediaProxyUrl": "https://..."
# Or runtime environment override for one process:
$env:RADIAL_MEDIA_PROXY_URL = $worker
```

Precedence: `MediaProxyUrl` in `settings.json` > `RADIAL_MEDIA_PROXY_URL` at
runtime > compile-time `RADIAL_MEDIA_PROXY_URL`. Empty or invalid values
silently disable the online source and the keyless sources are used. Only
`https://` origins (or `http://localhost` for `wrangler dev`) are accepted.

## 8. Verify the launcher

```powershell
.\dist\stage\launcher-ui.exe --media-health
```

The JSON reports `providers.onlineMediaEnabled`, `onlineMediaConfigured`,
`igdbViaOnlineService` and `steamGridDbViaOnlineService` as booleans only.

## 9. Maintenance switch

Set `MAINTENANCE = "1"` in `proxy/wrangler.toml` and redeploy
(`npx wrangler deploy`), or deploy a one-off override:

```powershell
npx wrangler deploy --var MAINTENANCE:1
```

Every endpoint then returns `503` with `Retry-After: 300`; clients fail open
to keyless sources. Set it back to `"0"` (or redeploy normally) to resume.

## 10. Rotate the keys

Rotate all three keys after any plain-text sharing:

1. Twitch Developer Console: reset the client secret (or create a new app).
2. SteamGridDB profile: regenerate the API key.
3. Re-run step 4 with the new values (stdin only, history disabled).
4. Optionally clear the cached Twitch token:
   `npx wrangler kv key delete --binding TOKEN_KV twitch_app_token_v1`.

## Free-plan limits (checked against Cloudflare docs on 2026-12-21)

| Product | Free-plan limit |
| --- | --- |
| Workers requests | 100,000 per day (resets 00:00 UTC) |
| Workers CPU | 10 ms per request |
| Workers subrequests | 50 per request (6 simultaneous connections) |
| Workers memory | 128 MB per isolate |
| KV | 1,000 writes/day, 100,000 reads/day, 1 GB storage |
| D1 | 100,000 rows written/day, 5,000,000 rows read/day, 5 GB storage, 10 databases |
| Durable Objects (SQLite only on free) | 100,000 requests/day, 13,000 GB-s/day, 5M rows read/day, 100,000 rows written/day, 5 GB storage |

When the daily Worker request limit is reached Cloudflare returns error 1027;
the launcher treats it as a transient failure and falls back to keyless
sources. Upstream budgets (`DAILY_UPSTREAM_BUDGET`, `IGDB_GATE_DAILY_BUDGET`,
`SGDB_GATE_DAILY_BUDGET`) trip earlier on purpose: misses then return `503`
with `Retry-After` while cache hits keep working.
