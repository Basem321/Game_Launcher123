# Zero-API-Key Experience

Radial Launcher is fully usable with **no API keys configured** and
no developer accounts. Keys for IGDB / SteamGridDB are optional
enrichment only; they are never needed to discover, browse, or
launch games, and missing keys never produce errors in the core UI.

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
  Steam/IGDB don't know a title (the legacy not-a-game cache is
  only honored if present; the current build never writes it).
  Ambiguous identity keeps the detected entry and offers the
  existing Fix Match flow instead of guessing.
- **Artwork (keyless sources first):** see the matrix below.
- **Everything offline:** discovery, search/filter/sort, icons,
  fallbacks, launching, collections, pins, and first-seen don't
  touch the network. Metadata enrichment that needs the network
  (Steam store pages, Wikipedia, trailers) degrades silently.

## Artwork fallback order (both Wheel and Cards)

| # | Source | API key | Internet | Offline | Notes |
|---|--------|---------|----------|---------|-------|
| 1 | User/Fix Match override (`overrides.json`, resolver cache) | No | No | Cached | Always wins; never overwritten automatically |
| 2 | Validated local cache (media cache, `artwork\` dir) | No | No | Yes | Magic-byte validated; corrupt entries are rejected and re-fetched |
| 3 | Steam CDN capsule `library_600x900.jpg`, then `header.jpg` (verified AppID only, 480 rejected) | No | Yes (first fetch) | After caching | Public CDN, no Steam Web API key; 404 → next source |
| 4 | Wikipedia artwork (resolver pipeline) | No | Yes (first fetch) | After caching | Keyless fallback in the media resolver |
| 5 | SteamGridDB grids (API v2, portrait preferred) | **Optional** | Yes | After caching | Skipped silently without a key; strict title gate (edition/remaster variants and ambiguous results rejected) |
| 6 | IGDB covers (resolver pipeline) | **Optional** | Yes | After caching | Only when Twitch/IGDB credentials are configured |
| 7 | Executable icon (existing `get_game_icon` extraction) | No | No | Yes | Meaningful local image for any detected game |
| 8 | Bundled deterministic fallback | No | No | Yes | Per-game hue derived from the game's stable identity + its initials; guaranteed non-empty in Cards (placeholder tile) and Wheel (label/icon slice) |

Failed sources fall through to the next one. Successful downloads
are size-capped (20 MB), magic-byte validated, and written
atomically. A game whose sources all failed is negative-cached
for 24 hours (`artwork\<stem>.fail.json`, voided automatically
when key configuration changes), so restarts don't re-hammer
providers. In-flight requests are deduplicated per game in the
frontend, downloads are lazy (visible tiles only), and nothing
artwork-related runs in the launch or Guard paths.

## Optional providers

Settings → **Optional Providers (API keys)**: SteamGridDB key and
IGDB Client ID/Secret. Stored DPAPI-encrypted in `settings.json`,
used only by the Rust backend, never exposed to the WebView.
**Test keys** validates against real endpoints (SteamGridDB
autocomplete; IGDB token + games query). An invalid/revoked key
only disables that provider (with a clear status message); cached
artwork and all other sources keep working.

## Media proxy (optional, unchanged)

`proxy/worker.js` remains available for distributors who want to
keep provider keys server-side (see `docs/PROXY.md`). It is never
required: with no proxy URL configured the keyless chain above
runs exactly the same.

## Limitations (honest)

- Official cover art can only be guaranteed where a verified
  source has it (Steam CDN for Steam games; otherwise icon/
  placeholder). No source is scraped or guessed.
- FolderScan/manual games without a Steam AppID and without
  configured keys rely on Wikipedia, the exe icon, or the bundled
  fallback — by design, never on a look-alike title match.
- The wheel's hero backdrop requires wide art; games with only
  portrait/icon art show the dark fallback backdrop (by design,
  to avoid stretching narrow art).
