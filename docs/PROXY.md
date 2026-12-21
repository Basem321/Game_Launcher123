# Online Media Service (IGDB-first Cloudflare Worker)

The launcher gets IGDB metadata and artwork, and extra SteamGridDB artwork,
from a small Cloudflare Worker in [`proxy/`](../proxy). The Worker holds the
three provider secrets (`TWITCH_CLIENT_ID`, `TWITCH_CLIENT_SECRET`,
`STEAMGRIDDB_API_KEY`) as encrypted Worker secrets; the launcher binary ships
**no key** and has **no key dialog**. If the Worker is off, unreachable, or
over budget, the launcher silently falls back to keyless sources (Steam CDN,
Wikipedia, local art, designed backdrops).

Deploy commands for the owner: [`proxy/DEPLOY.md`](../proxy/DEPLOY.md).

## Discovery summary (what existed before this service)

Before building anything, the repository was checked for an existing media
proxy, key handling, and key UI:

- **README / AGENTS.md / docs/DECISIONS.md:** the build was described as
  local-only with "no hosted media proxy" (`D-LOCAL-ONLY`); `proxy/` and
  `docs/PROXY.md` had been deleted by that cleanup. The owner's newer request
  explicitly reintroduces a **free-plan media metadata Worker** (no VPS, no
  relay, no kernel driver, no paid service); that conflict is recorded in
  `docs/DECISIONS.md` D15.
- **`crates/media`:** the resolver pipeline was `Steam → IGDB (direct keys) →
  SteamGridDB (direct keys) → Wikipedia → Local`. IGDB and SteamGridDB needed
  user-supplied keys (`RADIAL_IGDB_CLIENT_ID`, `RADIAL_IGDB_CLIENT_SECRET`,
  `RADIAL_STEAMGRIDDB_API_KEY`, gitignored `Secrets.rs`, or DPAPI-encrypted
  `settings.json` values). Artwork download already had a host allowlist
  (`steamstatic.com`, `akamaized.net`, `igdb.com`, `steamgriddb.com`,
  `wikimedia.org`, `wikipedia.org`) and validated magic bytes/dimensions.
- **Settings UI:** the dialog had an "Optional Providers (API keys)" section
  with password fields, Save/Clear/Test buttons, and the Tauri commands
  `get_media_credential_status`, `test_media_connections`,
  `set_media_credentials`.
- **`docs/SECRETS.md`, `docs/ZERO_API_KEY_EXPERIENCE.md`:** documented
  zero-key operation plus the optional DPAPI key path.
- **`build.ps1` / `tools/check-distribution-secrets.ps1`:** failed a
  `RADIAL_DISTRIBUTION=1` build when a compile-time key in `Secrets.rs` was
  non-empty.
- **`installer/`:** had no media-proxy parameter; `build.ps1` now accepts
  `-MediaProxyUrl` (or `RADIAL_MEDIA_PROXY_URL`) to bake the public Worker URL.

What changed: the key dialogs and key-bearing Tauri commands were removed, the
resolver asks the Worker first for IGDB/SGDB, the Worker is the only holder of
provider keys, and keyless sources remain the fallback.

## Architecture

```
Launcher (Rust, crates/media)
  MediaResolver
    1. IGDB via Worker      GET /v1/match  ->  GET /v1/game/{id}
    2. SteamGridDB via Worker GET /v1/sgdb/match -> GET /v1/sgdb/art/{id}
    3. Steam keyless         storesearch + appdetails + CDN asset ladder
    4. artwork_select: best portrait / wide image across all candidates
    5. Wikipedia (only if still no image)
    6. Local fallback + designed backdrop
        |
        v  HTTPS (short timeouts, jittered retries, circuit breaker)
Cloudflare Worker (proxy/, free plan)
  worker.js      routing, per-IP / per-install rate limits, maintenance switch
  handlers.js    validation, cache read, stale-while-revalidate, coalescing
  cache.js       Cache API (hot) + D1 (durable)
  gate.js        SQLite-backed Durable Objects: token bucket, concurrency,
                 queue, daily upstream budget (IGDB and SGDB separately)
  upstream.js    Twitch client-credentials token (KV cached, refreshed once on
                 401) and IGDB/SGDB HTTP calls
  igdb.js / sgdb.js / normalize.js   fixed field lists, normalized responses
```

Worker source is modular ES modules (no bundler); tests run with
`cd proxy && node --test test/*.test.mjs` (mocked `fetch` + fake storage, no
live network).

## Endpoints (GET only; everything else returns 404)

| Endpoint | Query / path | Returns |
|---|---|---|
| `/v1/health` | — | `{schema, status, service:"radial-media", configured:{igdb,steamgriddb}, endpoints}` — booleans only |
| `/v1/match` | `title` (required, trimmed, ≤120 chars, rejects control chars and `"`/`\`), optional `year` (1950–2100), `platform` (≤40 chars), `steam` (numeric, 480 rejected) | `{schema:1, candidates:[{id, name, releaseYear, score}]}`, ≤5 candidates sorted by score. With `steam`, an exact Steam external-id match is returned first. |
| `/v1/game/{id}` | numeric id (1–12 digits) | `{schema:1, id, name, summary, genres, releaseYear, developers, publishers, cover:{imageId}\|null, artworks:[{imageId,width,height}], screenshots:[...], url}` (IGDB page URL only if it is `igdb.com`) |
| `/v1/sgdb/match` | `title` (same validation), optional `steam` | `{schema:1, gameId, name}`; strict normalized title equality, ambiguous results return 404 |
| `/v1/sgdb/art/{id}` | numeric id | `{schema:1, gameId, heroes, grids, logos}` — each item `{url, width, height, style, score}`; non-adult filters (`nsfw=false&humor=false&epilepsy=false&one_type=false`), only `cdn.steamgriddb.com` / `cdn2.steamgriddb.com` HTTPS URLs, small/narrow heroes dropped; 404 when all lists are empty |

Errors are generic JSON (`{schema:1, error, retryAfterSec?}`): `400
invalid_request`, `404 not_found`, `429 rate_limited`, `503 maintenance |
budget_exhausted | busy | igdb_unconfigured | sgdb_unconfigured |
igdb_upstream | sgdb_rejected | ...` with `Retry-After` where applicable.
Upstream bodies, tokens, and secret values are never returned, logged, or
echoed.

### Client image rules

- IGDB images use only `https://images.igdb.com/igdb/image/upload/<size>/<imageId>.jpg`
  with size tokens `t_1080p` (wide backdrops/artworks/screenshots) and
  `t_cover_big_2x` (528×748 portrait cover).
- SGDB images must be on the two documented SGDB CDN hosts (https, no
  userinfo/whitespace).
- Every image URL that reaches the UI is validated again by the Rust download
  path (HTTP 200, magic bytes, decoded dimensions, 20 MB cap, aspect ratio).
- Portrait: smallest width 200, height 300, `h > w`; ranked by area and
  closeness to 2:3. Wide: width ≥ 1280, ratio ≥ 1.3; ranked by area and
  closeness to 16:9. Low-resolution or narrow images never become the
  fullscreen backdrop (the UI probes `naturalWidth >= 1280` and ratio ≥ 1.3,
  otherwise the designed backdrop is shown).

## Client behavior

- **Order:** IGDB via Worker (metadata, cover, wide art) → SteamGridDB via
  Worker (extra heroes/grids/logos) → keyless Steam (metadata, video, CDN
  ladder) → best image per field chosen across all candidates → Wikipedia only
  when still no image → local fallback/designed backdrop. Metadata prefers
  IGDB; each image field is picked independently by validated resolution and
  aspect ratio with source priority IGDB > SteamGridDB > Steam > other.
- **Matching:** when the Steam AppID is known, `/v1/match?title=...&steam=...`
  is asked first; an exact Steam match (score 1) is accepted even if the
  localized title differs. Otherwise the existing title similarity gate runs
  on returned candidates; a rejected candidate is never fetched. A manual Fix
  Match override or a stored IGDB/SGDB id calls only `/v1/game/{id}` /
  `/v1/sgdb/art/{id}`. Resolved ids are stored permanently in
  `%APPDATA%\RadialLauncher\media_ids.json`; Rescan Media and Fix Match clear
  them for that game.
- **Configuration:** the Worker URL is public and resolved in this order:
  `MediaProxyUrl` in `settings.json` > `RADIAL_MEDIA_PROXY_URL` at runtime >
  compile-time default baked by `build.ps1 -MediaProxyUrl`. Only `https://`
  origins (or `http://localhost` / `127.0.0.1` for `wrangler dev`) are
  accepted; empty or invalid values silently disable the online source.
- **Privacy toggle:** Settings → *Use online media service* (default on) with
  the one-line disclosure "When on, game titles are sent to the media service
  to fetch artwork and info. Off means keyless sources only." Off means the
  Worker is never contacted. A random per-install id (`install_id.txt`, 32 hex
  chars, sent as `X-Radial-Install-Id`) is created on first run and can be
  reset in Settings; it is a rate-limit hint, never an auth token.
- **Resilience:** Worker requests use a short 8 s total timeout, at most 3
  attempts with jittered exponential backoff (250 ms base, cap 5 s for
  `Retry-After`), and a circuit breaker that skips the Worker for 10 minutes
  after 3 consecutive failures (one half-open probe after that). Any Worker
  failure is fail-open: resolution continues with keyless sources. The 100-game
  Worker-503 fixture test shows every game still gets a result and the breaker
  bounds Worker calls.
- **No 24-hour penalty for transient failures:** the media failure cache now
  remembers transient failures (network, 429, 503) for at most 2 hours
  (`RETRYABLE_TTL_MS`), while real not-found answers keep their longer TTL.
  Artwork hero/card retries keep 2/5/15-minute backoff (1 h cap) honoring
  `Retry-After`; only a definitive 404/410 may be cached for 24 hours.
- **No key dialogs:** the Settings key fields, Save/Clear/Test buttons, and
  `get_media_credential_status` / `test_media_connections` /
  `set_media_credentials` commands were removed. The only own-key path is a
  hidden developer env opt-in (`RADIAL_MEDIA_DEV_OWN_KEYS=1`) that is not
  reachable from the UI.

## Storage and caching

- **Hot cache:** Cloudflare Cache API (`X-Cache: HIT | STALE | MISS`), not
  used for `not_found` or `error` entries.
- **Durable cache:** D1 table `cache(key, kind, body, fetched_at, expires_at)`
  (`proxy/migrations/0001_init.sql`). KV is used only for the Twitch app token
  because the free plan allows 1,000 KV writes/day.
- **TTLs (defaults):** match hit 30 days, game hit 14 days with 24 h
  stale-while-revalidate (serve stale + background refresh), SGDB match 30 days,
  SGDB art 14 days with 24 h stale window, not-found 24 h, upstream errors
  ≤60 s.
- **Coalescing:** simultaneous misses for the same key share one upstream call.
- **Upstream gate:** one global SQLite-backed Durable Object per provider
  (`IgdbGate`, `SgdbGate`, `new_sqlite_classes`). IGDB: 3 req/s, capacity 3,
  max 6 concurrent, queue 32, 4 s queue timeout. SGDB: 2 req/s, capacity 2,
  max 4 concurrent, queue 24, 4 s timeout. The same DO tracks the daily
  upstream budget (`DAILY_UPSTREAM_BUDGET`, default 20,000): once exhausted,
  misses return `503` with `Retry-After: 3600` while cache hits still work.

## Abuse controls and knobs (all in `proxy/wrangler.toml` `[vars]`, no secrets)

| Variable | Default | Purpose |
|---|---|---|
| `TTL_MATCH_HIT_SEC`, `TTL_GAME_HIT_SEC`, `TTL_GAME_STALE_SEC`, `TTL_SGDB_MATCH_HIT_SEC`, `TTL_SGDB_ART_HIT_SEC`, `TTL_NOT_FOUND_SEC`, `TTL_ERROR_SEC` | 2592000 / 1209600 / 86400 / 2592000 / 1209600 / 86400 / 60 | Cache lifetimes |
| `RATE_LIMIT_PER_IP` | 120 / min | Per client IP (edge `CF-Connecting-IP`) |
| `RATE_LIMIT_PER_INSTALL` | 240 / min | Per `X-Radial-Install-Id` header hint |
| `DAILY_UPSTREAM_BUDGET` | 20000 | Daily upstream calls per provider (DO counter) |
| `IGDB_GATE_RATE_PER_SEC`, `_CAPACITY`, `_MAX_CONCURRENT`, `_QUEUE_LIMIT`, `_QUEUE_TIMEOUT_MS` | 3 / 3 / 6 / 32 / 4000 | IGDB token bucket + queue |
| `SGDB_GATE_RATE_PER_SEC`, `_CAPACITY`, `_MAX_CONCURRENT`, `_QUEUE_LIMIT`, `_QUEUE_TIMEOUT_MS` | 2 / 2 / 4 / 24 / 4000 | SGDB token bucket + queue |
| `MAINTENANCE` | `0` | `1` makes every endpoint return `503` + `Retry-After: 300` |

Also enforced in code: strict query validation (rejecting quotes, backslashes,
control characters, over-long titles), fixed upstream field lists, bounded
response size (48 KB) and upstream body size (512 KB), GET-only routing,
generic errors, and a Twitch token that is cached in KV with an expiry margin,
refreshed once on a 401, and never returned.

## Free-plan limits (checked against Cloudflare docs on 2026-12-21)

| Product | Free-plan limit |
|---|---|
| Workers requests | 100,000 per day |
| Workers CPU | 10 ms per request |
| Workers subrequests | 50 per request (6 simultaneous connections) |
| Workers memory | 128 MB per isolate |
| KV | 1,000 writes/day, 100,000 reads/day, 1 GB |
| D1 | 100,000 rows written/day, 5,000,000 rows read/day, 5 GB, 10 databases |
| Durable Objects (SQLite only on free) | 100,000 requests/day, 13,000 GB-s/day, 5M rows read/day, 100,000 rows written/day, 5 GB |

When the Worker's daily request limit is hit, Cloudflare returns error 1027;
the launcher treats it as transient and falls back to keyless sources.

## Privacy — what the Worker sees and stores

- **Sees:** the request path/query (game title, optional year/platform/Steam
  AppID, or a numeric IGDB/SGDB id), the `X-Radial-Install-Id` header if
  present, and the client IP at Cloudflare's edge (`CF-Connecting-IP`) for the
  per-IP rate-limit counter. That counter is in-memory per isolate and is not
  written to D1/KV.
- **Stores:** D1 cache rows keyed by the normalized query (`kind:{json params}`)
  or numeric id, holding the normalized response body and timestamps — no IP
  address and no install id. KV stores only the Twitch app token. The Worker
  writes no title+IP log and does not log request bodies or headers.
- **Does not store:** provider secrets in any cache/log/response; the token is
  never returned to clients; upstream payloads are normalized, never passed
  through raw.
- **Client side:** `media_ids.json` stores only resolved numeric ids per game;
  `install_id.txt` holds the random id; `settings.json` holds
  `OnlineMediaEnabled` (bool) and optionally `MediaProxyUrl`. No provider
  secret is stored by the current UI.

## Decisions and conflict resolutions

- **Free-plan media metadata Worker allowed (D15):** the owner's explicit
  request for an IGDB-first Worker supersedes the "no hosted media proxy" part
  of `D-LOCAL-ONLY` for this one Cloudflare Worker only. Still zero-cost, no
  VPS, no relay, no kernel driver; the app stays fully usable with the Worker
  off. Recorded in `docs/DECISIONS.md` D15.
- **Keys only on the Worker:** all three provider secrets are set with
  `wrangler secret put` via stdin (shell history disabled) and read only from
  `env`. The Worker entry point never references `TWITCH_CLIENT_SECRET`
  directly; `upstream.js` is the single reader. No key value is written to any
  file, test, doc, script, log, or commit.
- **D1, not KV, for the durable cache:** KV free tier allows only 1,000 writes
  per day; D1 allows 100,000 row writes/day and is a better fit for
  cache rows with TTLs.
- **Empty SGDB art is a cached 404:** avoids re-querying games with no art and
  keeps the client on keyless sources.
- **Transient failures cached ≤2 hours** (`crates/media/src/failure_cache.rs`),
  not 24 hours, so a temporary Worker outage does not hide online media for a
  day.
- **SGDB 401/403/5xx → 503 with `Retry-After`** (never a raw upstream body);
  IGDB 429/5xx → 503 `igdb_upstream`; IGDB 401 triggers exactly one token
  refresh.
- **URL precedence:** settings `MediaProxyUrl` > runtime env > compile-time
  default; an invalid higher layer is skipped, never allowed to disable a valid
  lower one. Empty chain = online source silently off.
- **Developer own-key path kept but hidden:** `RADIAL_MEDIA_DEV_OWN_KEYS=1`
  re-enables the legacy direct-key IGDB/SGDB path for local development; it is
  not shown anywhere in the UI and does not affect release builds.
- **SGDB image hosts are strict:** only `cdn.steamgriddb.com` and
  `cdn2.steamgriddb.com`; any other host is dropped before it reaches the
  client or the cache.

## Measured results

**Deployed and live-verified on 2026-12-21** (owner-run; raw report committed at
[`proxy/smoke.json`](../proxy/smoke.json)).

| Item | Value |
|---|---|
| Public Worker URL | `https://radial-media.kmr402050.workers.dev` |
| D1 durable cache | `radial-media-cache` (id `93868ba3-8b77-4e80-811b-7c7c1aa407dc`), migration `0001_init.sql` applied remotely |
| KV namespace | `TOKEN_KV` (id `63f842c13a12451193899ac5711696ea`), Twitch token only |
| Secrets | `TWITCH_CLIENT_ID`, `TWITCH_CLIENT_SECRET`, `STEAMGRIDDB_API_KEY` uploaded with `wrangler secret put` via stdin (values REDACTED, never in the repo) |
| `/v1/health` | `200 OK`, `configured: { igdb: true, steamgriddb: true }` |
| Release build | `build.ps1 -MediaProxyUrl https://radial-media.kmr402050.workers.dev`; URL string present once in `dist/stage/launcher-ui.exe`; `--media-health` reports `onlineMediaEnabled`, `onlineMediaConfigured`, `igdbViaOnlineService`, `steamGridDbViaOnlineService` all `true` with no runtime env override |

### Smoke run (`node proxy/smoke.mjs <url> --out proxy/smoke.json`)

Started `2026-12-21T14:31:05Z`; 63 neutral titles with Steam AppIDs; cold pass
followed immediately by a warm pass.

| Pass | Games | Metadata | Portrait | Wide | Portrait/Wide from IGDB | Requests | Statuses | Cache | avg / p95 / max ms |
|---|---|---|---|---|---|---|---|---|---|
| Cold | 63 | 31 | 31 | 31 | 31 / 31 | 190 | 123×200, 64×429, 3×503 | 0 HIT, 126 MISS, 64 NONE | 767 / 2049 / 4302 |
| Warm | 63 | 28 | 31 | 31 | 28 / 28 | 190 | 118×200, 66×429, 3×503, 3×status-0 | 6 HIT, 115 MISS, 69 NONE | 830 / 3389 / 4797 |

What the numbers mean (honest reading):

- The first 31 of 63 titles in the list resolved end-to-end: IGDB metadata,
  portrait cover and wide art, plus the SGDB lookup.
- The remaining 32 titles returned `429 rate_limited` because the smoke script
  fires 4 Worker requests per game (IGDB match + game, SGDB match + art) with
  no pacing, so one edge IP exhausts `RATE_LIMIT_PER_IP = 120` per minute after
  roughly 30 games. This is the per-IP abuse limit doing its job on an unpaced
  burst, not an upstream failure; a paced run or a higher limit has **not** been
  measured yet.
- 3 requests returned transient `503` (concurrent IGDB gate queue) in the cold
  pass and 3 requests failed at the network layer (`status 0`) in the warm
  pass. The launcher treats both as transient and falls back to keyless
  sources; the 10-minute circuit breaker bounds repeated failures.
- Warm-pass cache hits were only 6 because most warm requests arrived inside the
  same 60-second rate window and were rejected before the cache lookup.
- Measured against this one live Worker from one machine; not a multi-user
  benchmark.

### Owner follow-ups

- **Rotate the three provider keys** (they were shared in plain text with the
  build session; treat them as compromised) and re-run `proxy/DEPLOY.md` step 4,
  then optionally delete the cached token
  (`npx wrangler kv key delete --binding TOKEN_KV twitch_app_token_v1`).
- If a full library should resolve in one burst without hitting `429`, raise
  `RATE_LIMIT_PER_IP` (e.g. `"600"`) and `RATE_LIMIT_PER_INSTALL` (e.g.
  `"1200"`) in `proxy/wrangler.toml` and run `npx wrangler deploy`; the global
  IGDB/SGDB gates and the daily upstream budget still bound upstream traffic.
  Re-run `proxy/smoke.mjs` afterwards and replace the table above.

## Honest limits

- The Worker hides the provider secrets but cannot make abuse impossible: the
  public URL can be called by anyone, so per-IP/install limits and the daily
  upstream budget are best-effort mitigations on the free plan, not a security
  boundary.
- The IGDB rate limit (4 req/s, 8 open requests) is shared by **all** launcher
  users through this one Worker; the 3 req/s gate leaves headroom but heavy
  concurrent use queues requests and may return `503 busy` for misses (cache
  hits keep working).
- The free plan allows 100,000 Worker requests/day; heavy first-time libraries
  on many machines in one day can exhaust it. The launcher then falls back to
  keyless sources until the reset.
- IGDB is free for non-commercial use; commercial use requires a Twitch/IGDB
  partnership. SteamGridDB artwork is subject to its own API terms.
- Coverage depends on IGDB/SGDB matching; unmatched games fall back to keyless
  Steam/Wikipedia/local art and the designed backdrop, never to a look-alike
  guess.
- The launcher itself never calls IGDB, Twitch, or SteamGridDB with keys.

## Attribution (required where data appears)

- **IGDB:** Settings → *About & Attribution* states "IGDB data is provided by
  IGDB.com" with a link to <https://www.igdb.com>; the hero view shows
  "Metadata & art from IGDB" with the game's IGDB link whenever IGDB data is
  displayed.
- **SteamGridDB:** Settings → *About & Attribution* links
  <https://www.steamgriddb.com>; the hero view shows "Artwork from
  SteamGridDB" when SteamGridDB artwork is selected.
- External links use `rel="noopener noreferrer"`.

## Tests

- **Worker (`cd proxy && node --test test/*.test.mjs`):** routing/404s/methods,
  validation and injection rejection, normalization, cache hit/miss/stale/
  negative, coalescing, token refresh on 401, upstream 429/5xx, token
  bucket/queue, per-IP/install limits, daily budget, maintenance, SGDB
  match/art normalization and host filtering, and no secret/token in any
  response or error.
- **Client (mock transport):** IGDB-first merge and stored-id reuse, IGDB no
  match → Steam, IGDB without art keeps IGDB metadata, per-field best image
  across three sources, low-res rejection, Steam AppID exact match, title gate,
  Fix Match override, SGDB host allowlist, Retry-After backoff, circuit
  breaker, toggle off / empty URL = zero Worker calls, and the 100-game
  Worker-503 fixture.
- **UI contracts (`tools/test-media-service.mjs`):** no key dialog anywhere,
  toggle + disclosure + install-id reset exist, attribution present, no
  key-bearing commands registered, low-res backdrop guard, URL configurability,
  and no secret values in deploy files.
- **Secret scan (`tools/check-committed-secrets.mjs`, run in
  `RADIAL_DISTRIBUTION=1` builds):** fails if a key-like string is committed;
  tests plant synthetic values and confirm placeholder/test values are ignored.
