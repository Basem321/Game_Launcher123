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

## 3D Mascot
- `assets/web/mascot/character.glb` is RobotExpressive by Tomas Laulhe (Quaternius),
  dedicated to the public domain under CC0 1.0. Don McCurdy modified the model and
  added the facial morph targets; see `assets/web/mascot/CREDITS.txt`.
- The local Three.js runtime and GLTFLoader utilities are from `three@0.186.1`
  (npm, published 2026-09-24; [package](https://www.npmjs.com/package/three/v/0.186.1),
  [upstream source](https://github.com/mrdoob/three.js/tree/r186)). The package is
  MIT licensed; its license is included at `assets/web/mascot/lib/LICENSE`.
- The mascot page imports only local files through `mascot.local`; it has no CDN or
  external network dependencies.
