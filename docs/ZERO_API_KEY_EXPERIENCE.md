# Zero-API-Key Experience

Radial Launcher is fully usable with **no API keys configured** and
no developer accounts. Provider keys (IGDB/Twitch, SteamGridDB) live only in
the optional free-plan Cloudflare Worker (`proxy/`, see
[`docs/PROXY.md`](PROXY.md)); the launcher ships no key and has **no key
dialog**. The online media service is on by default with a one-line privacy
disclosure in Settings and can be switched off; with it off, or when it is
unreachable, the keyless sources below keep working. Missing keys or a missing
Worker never produce errors in the core UI.

## What works without keys

- **Game discovery (100% local, no network, no admin):** Steam
  (`libraryfolders.vdf` + `appmanifest_*.acf` across all libraries),
  Epic (.item manifests), GOG (registry), Xbox (`XboxGames`),
  EA Desktop, Ubisoft Connect, Battle.net, Windows uninstall
  registry (games only), FolderScan (game folders + shortcuts),
  and manual entries. Results are deduplicated by stable identity
  (provider ID → Steam AppID → install path/title) and cached in
  `library.json`; startup paints from that cache instantly and the
  live scan refreshes it in the background.
- **Identity ≠ artwork:** a game is listed even if no metadata
  provider can identify it. Nothing is silently dropped because
  Steam/IGDB don't know a title. Ambiguous identity keeps the
  detected entry and offers the existing Fix Match flow instead
  of guessing.
- **Legacy identity-cache migration:** older builds could write
  `GameIdentityGate`/`NotAGame` verdicts into `cache_failures.json`
  that suppressed games for up to 30 days. The current build
  removes the discovery filter entirely and, on the first scan,
  strips only those obsolete records from the failure cache —
  unrelated per-provider media failures (NotFound/Network/
  RateLimited/InvalidKey with their TTLs) are preserved, as are
  user hides in `hidden.json` and the Spacewar/480 exclusion.
- **Bounded concurrent discovery:** all ten providers run through
  a persistent worker manager (`worker_manager.rs`): at most one
  worker thread per provider exists for the whole process
  lifetime, reused across scans. Each dispatch carries its own
  deadline (20s) and cooperative cancellation flag (FolderScan
  checks its token throughout; other providers are short bounded
  local reads). A timed-out/busy provider is never duplicated —
  rescans against a still-running worker are rejected as `busy`
  (diagnosed, cached games preserved), and a stuck worker recovers
  automatically when its call eventually returns. Rust cannot
  safely kill a thread, so a worker blocked in an uninterruptible
  OS call stays marked busy until it returns; the total thread
  count stays bounded by the provider count, never by rescan
  count. Scans are serialized process-wide. Every scan writes one
  structured line per provider to `logs\discovery.log`
  (`provider <name> duration_ms=<n> games=<n>
/// result=ok|timeout|cancelled|busy|shutdown|empty-preserved`),
  so a slow source is identifiable at a glance (on the reference
  machine FolderScan dominates at ~0.8–2.2s; all others ≤40ms).
  The merged result is saved back to `library.json` atomically,
  keeping first paint fresh. Closing the window signals all
  workers to cancel and stop accepting work.
- **Artwork (online service first, keyless fallback):** see the matrix below.
- **Everything offline:** discovery, search/filter/sort, icons,
  fallbacks, launching, collections, pins, and first-seen don't
  touch the network. Metadata enrichment that needs the network
  (online media service, Steam store pages, Wikipedia, trailers) degrades
  silently.

## Artwork and metadata order (both Wheel and Cards)

Resolver order is IGDB → SteamGridDB → Steam → best-image selection across all
candidates → Wikipedia (only if still no image) → local fallback/designed
backdrop. Portrait and wide images are ranked per field by validated
resolution and aspect ratio, with source priority IGDB > SteamGridDB > Steam >
other; metadata prefers IGDB.

| # | Source | API key in launcher | Internet | Offline | Notes |
|---|--------|---------------------|----------|---------|-------|
| 1 | User/Fix Match override (`overrides.json`, resolver cache) | No | No | Cached | Always wins; never overwritten automatically |
| 2 | Validated local cache (media cache, `artwork\` dir) | No | No | Yes | Magic-byte validated; corrupt entries are rejected and re-fetched |
| 3 | IGDB via the online media service (`/v1/match`, `/v1/game/{id}`) | No (held by Worker) | Yes (first fetch) | Cached | Metadata, portrait cover (`t_cover_big_2x`, 528×748), wide artworks/screenshots (`t_1080p`), IGDB page link; resolved id stored in `media_ids.json` |
| 4 | SteamGridDB via the online media service (`/v1/sgdb/match`, `/v1/sgdb/art/{id}`) | No (held by Worker) | Yes (first fetch) | Cached | Extra heroes/grids/logos; only `cdn.steamgriddb.com` / `cdn2.steamgriddb.com` hosts; non-adult filters |
| 5 | Steam CDN portrait ladder: `library_600x900.jpg` → `capsule_616x353.jpg` → `header.jpg` (verified AppID only, 480 rejected) | No | Yes (first fetch) | After caching | Public CDN, no Steam Web API key; 404 → next source |
| 6 | Steam CDN wide hero ladder (backdrop): `library_hero.jpg` → first 3 `screenshots[].path_full` (keyless appdetails) → `background_raw` → `page_bg_generated_v6b.jpg` → `header.jpg` last | No | Yes (first fetch) | After caching | Every candidate validated: HTTP 200, magic bytes, dimensions (width ≥ 1280, ratio ≥ 1.3), 20 MB cap; `logo.png` is the keyless logo asset |
| 7 | Wikipedia artwork (resolver pipeline) | No | Yes (first fetch) | After caching | Last remote fallback, only when still no image |
| 8 | Non-Steam local art: Xbox `MicrosoftGame.Config` splash/logo assets and `.url` shortcut `IconFile` | No | No | Yes | Paths must stay inside the game's own directory with a raster extension |
| 9 | Executable icon (existing `get_game_icon` extraction) | No | No | Yes | Meaningful local image for any detected game |
| 10 | Designed backdrop / bundled deterministic fallback | No | No | Yes | Wide backdrop: blurred portrait, icon/logo on an accent gradient, or initials on a deterministic hue gradient derived from the game's stable identity. Cards/Wheel: per-game hue + initials; guaranteed non-empty |

## Online media service (Settings toggle)

- Settings → **Artwork & Metadata** has one switch: **Use online media
  service** (default on) and the disclosure *"When on, game titles are sent to
  the media service to fetch artwork and info. Off means keyless sources only."*
- The Worker URL is public and baked at build time (`build.ps1
  -MediaProxyUrl`, compile-time `RADIAL_MEDIA_PROXY_URL`), overridable by the
  `RADIAL_MEDIA_PROXY_URL` env var or a `MediaProxyUrl` setting. An empty URL
  silently disables the online source.
- A random install id (`install_id.txt`) is sent as `X-Radial-Install-Id` as a
  rate-limit hint; Settings can reset it. It is not an auth token.
- Toggling the switch clears artwork failure records so the next render
  retries with the new source set.
- The Worker holds `TWITCH_CLIENT_ID`, `TWITCH_CLIENT_SECRET`, and
  `STEAMGRIDDB_API_KEY` as encrypted secrets; the launcher binary and WebView
  never see them. There is no own-key entry in normal UI, first-run, or
  Settings. A hidden developer-only env opt-in (`RADIAL_MEDIA_DEV_OWN_KEYS=1`)
  can re-enable the legacy direct-key path locally; it is not reachable from
  the UI and is not used in release builds.

## Wide hero backdrop ladder

The keyless wide backdrop is cached under `artwork\hero\<stem>.<ext>` with a
query-stripped provenance sidecar (`<stem>.json`). The Steam store appdetails
call is keyless (`store.steampowered.com/api/appdetails?...&filters=screenshots,basic`)
and only HTTPS asset URLs on Steam CDN hosts are accepted from its JSON.
Every image is downloaded anonymously through the same allowlisted, redirect-
revalidated, size-capped (20 MB) and magic-byte-checked path as card art, then
dimension-validated (width ≥ 1280 and aspect ratio ≥ 1.3; 4:3 or wider). If no
candidate passes, the backend records a retry and the UI shows the designed
backdrop — never a stretched narrow image.

## Designed backdrop

When no validated wide image exists, the UI never shows a bare "No game
artwork available" message while any asset exists:

1. **Blurred portrait** — the cover/poster fills the backdrop blurred and
   darkened (`hero-backdrop.js`, `.game-backdrop.is-blurred`).
2. **Icon on accent gradient** — the game icon/logo sits on a radial accent
   plus deterministic-hue gradient.
3. **Deterministic hue gradient** — game initials on a hue derived from the
   stable identity (same game always gets the same hue, online or offline).

## Pacing and retry policy

- A spacing limiter (minimum interval between hero downloads) prevents bursts.
- Transient failures (HTTP 429, 5xx, network errors, invalid payloads) back
  off **2 → 5 → 15 minutes, capped at 1 hour**. `Retry-After` (delta seconds
  or HTTP date) is honored and capped at 1 hour.
- **429 and network errors never get the 24-hour cache.** Only a definitive
  404/410 (every ladder candidate missing) may be remembered for 24 hours.
- Worker requests (IGDB/SGDB) use an 8 s timeout, at most 3 attempts with
  jittered exponential backoff (250 ms base; `Retry-After` honored up to 5 s,
  longer waits fail open immediately) and a circuit breaker that skips the
  Worker for 10 minutes after 3 consecutive failures (one half-open probe).
  Any Worker failure falls back to keyless sources.
- The media resolver's transient failure cache (network, 429, 503) keeps a
  short 2-hour TTL — never 24 hours — so a temporary outage does not hide
  online media for a day. Real not-found answers keep the longer TTL.
- During backoff no network request is made for that game. An offline first
  run records a short (2-minute) backoff and paints the designed backdrop
  immediately; nothing blocks discovery, browsing, or launching.
- Retry state is stored per game in `artwork\hero\<stem>.retry.json`
  (`attempts`, `nextAtMs`, `kind`, `longCache`); a successful fetch clears it.

## Media health

- `launcher-ui.exe --media-health` prints a read-only JSON summary: library
  size, cached card/hero counts, card fail records, pending hero retries with
  their kind/attempts, online-media **booleans** (`onlineMediaEnabled`,
  `onlineMediaConfigured`, `igdbViaOnlineService`,
  `steamGridDbViaOnlineService` — never key values or secret-bearing URLs),
  the ladder order, and the retry policy.
- `scripts\user\media-health.ps1` wraps the flag, prints a human summary and
  can write the JSON with `-OutFile`.
- `tests/fixtures/media/steam_ladder_golden.json` pins the ladder order and
  `tests/fixtures/media/steam_404_100_games.json` pins 100 synthetic
  404 games for the retry-policy test (no real titles or AppIDs).

Failed sources fall through to the next one. Successful downloads
are size-capped (20 MB), magic-byte validated, and written
atomically. A game whose sources all failed is negative-cached
for 24 hours (`artwork\<stem>.fail.json`), so restarts don't
re-hammer providers. The record stores only a timestamp and
whether the online media service was active — never secret material.
**Configuration changes:** toggling *Use online media service* in Settings
immediately deletes all negative-cache records (positive artwork is
untouched), so switching the service on/off retries artwork on the next tile
render instead of waiting out the TTL. Fix Match and Rescan Media clear the
single game's record and its stored `media_ids.json` ids the same way. A
non-secret configuration revision is bumped on every invalidation: an artwork
request that started under the old configuration refuses to write its failure
record if the revision moved meanwhile, so stale in-flight work cannot
resurrect a just-invalidated entry. A `RADIAL_MEDIA_PROXY_URL` change between
restarts can still wait out the remaining TTL (≤24h) — use Settings save or
Rescan Media to force an immediate retry. In-flight requests are
deduplicated per game in the frontend, downloads are lazy
(visible tiles only), and nothing artwork-related runs in the
launch or Guard paths.

**Transactional failure cache:** every writer of
`cache_failures.json` (resolver failure recording/clearing,
legacy gate migration) goes through
`MediaFailureCache::update_transaction`, which holds a per-path
lock across the whole load → mutate → save sequence and merges
each writer's delta into the latest committed file — concurrent
updates can no longer overwrite each other (atomic rename alone
never provided that guarantee). The lock is in-process; the
launcher's single-instance architecture guarantees no second
process writes this file.

## Service status and attribution

Settings shows the online media service state (configured host or "not
configured", on/off, paused after repeated failures) and a **Reset install
id** button. Settings → **About & Attribution** credits IGDB and SteamGridDB
with links, and the hero view shows "Metadata & art from IGDB" / "Artwork
from SteamGridDB" wherever their data is displayed. The Worker's own limits
(free plan, shared IGDB rate limit, abuse controls) are documented in
[`docs/PROXY.md`](PROXY.md).

## Limitations (honest)

- Official cover art can only be guaranteed where a verified
  source has it (IGDB via the Worker, SteamGridDB via the Worker, or the
  Steam CDN for Steam games; otherwise icon/placeholder). No source is
  scraped or guessed.
- FolderScan/manual games without a Steam AppID rely on IGDB through the
  online service, then keyless Steam, then Wikipedia, the exe icon, or the
  bundled fallback — never on a look-alike title match.
- The Worker hides the provider secrets but cannot make abuse impossible; the
  IGDB rate limit is shared by all launcher users and the free plan allows
  100,000 Worker requests/day. Commercial IGDB use requires a Twitch/IGDB
  partnership.
- The wheel's hero backdrop requires wide art; when a game has no validated
  wide asset (only portrait/icon art), the designed backdrop (blurred
  portrait, icon on accent gradient, or deterministic hue gradient) is shown
  instead of stretching narrow art.
- The Steam store appdetails call used for `screenshots[].path_full` /
  `background_raw` is best-effort and keyless; if it fails (offline, rate
  limited, region blocked), the ladder falls back to the CDN-only candidates
  (`library_hero.jpg`, `page_bg_generated_v6b.jpg`, `header.jpg`).
