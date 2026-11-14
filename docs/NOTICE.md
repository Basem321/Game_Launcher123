# NOTICE — Data sources & attribution

Radial Launcher enriches game cards with third-party metadata and artwork.

## IGDB (via Twitch API)
- "Game data provided by IGDB" — shown in Settings > footer of the dialog.
- IGDB requires an application registered at https://dev.twitch.tv/console/apps
  (Client ID + Client Secret). Client credentials are exchanged for a bearer token
  that is renewed 5 minutes before expiry.
- Terms: IGDB's API usage terms apply (free for non-commercial use; review
  https://api-docs.igdb.com/#terms-of-service before any public distribution).

## SteamGridDB
- "Artwork via SteamGridDB" — shown in Settings > footer of the dialog.
- Requires an API key from https://www.steamgriddb.com/profile/preferences/api.
- Requests filter `nsfw=false` and `humor=false` artwork.
- Review https://www.steamgriddb.com/api/v2 and their distribution terms before
  publishing this launcher publicly.

## Wikipedia
- Keyless English Wikipedia API for cover art and short descriptions on games that
  had no Steam / IGDB / SteamGridDB match. Requests identify themselves with a
  clear User-Agent ("RadialLauncher/4.0").

## Steam
- Public Steam storefront endpoints (storesearch / appdetails) provide official
  artwork, hero images and HLS/mp4 trailers for matched titles.

## Media Proxy (optional)
- `proxy/worker.js` is an optional Cloudflare Worker that holds provider keys as
  Secrets and resolves media for end users without keys. See docs/PROXY.md.
