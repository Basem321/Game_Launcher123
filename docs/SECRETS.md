# Media API keys — setup and distribution rules

Radial Launcher works with **zero API keys in the client**. The three provider
secrets — `TWITCH_CLIENT_ID`, `TWITCH_CLIENT_SECRET`, `STEAMGRIDDB_API_KEY` —
exist only as encrypted secrets on the optional free-plan Cloudflare Worker
(`proxy/`, see [`docs/PROXY.md`](PROXY.md) and
[`proxy/DEPLOY.md`](../proxy/DEPLOY.md)). The launcher binary, WebView,
settings file, logs, and commits contain no key value, and there is no key
entry dialog anywhere in the UI.

## Where secrets live

| Place | Contents | Rules |
|---|---|---|
| Cloudflare Worker secrets | `TWITCH_CLIENT_ID`, `TWITCH_CLIENT_SECRET`, `STEAMGRIDDB_API_KEY` | Set only with `wrangler secret put` via stdin, with shell history disabled (`proxy/DEPLOY.md` step 4). Never read back, never echo, never write to a file. |
| `proxy/wrangler.toml` `[vars]` | Public TTL/rate/budget knobs only | Never put a secret value here. |
| `proxy/.dev.vars` (local dev only) | Optional local Worker secrets | Gitignored; never commit. |
| Launcher build | Public Worker URL only (`RADIAL_MEDIA_PROXY_URL` via `build.ps1 -MediaProxyUrl`) | The URL is public and safe to commit; it is not a secret. |
| `%APPDATA%\RadialLauncher\settings.json` | `OnlineMediaEnabled` (bool), optional `MediaProxyUrl` | No provider secret is written by the current UI. |

The Worker reads secrets only from `env` (`upstream.js` is the single reader;
`worker.js` never references `TWITCH_CLIENT_SECRET`). The Twitch
client-credentials token is cached in KV with an expiry margin, refreshed once
on a 401, and never returned to clients or written to logs/responses. All
Worker errors are generic (`igdb_unconfigured`, `token_rejected`,
`sgdb_rejected`, ...) with no upstream body or secret material.

## Legacy / developer-only own-key path

Older builds stored keys in DPAPI-encrypted `settings.json`
(`IgdbClientSecretEncrypted`, `SteamGridDbApiKeyEncrypted`, `dpapi:v1:`) or in
a gitignored `crates/media/src/Secrets.rs` with optional
`RADIAL_IGDB_CLIENT_ID`, `RADIAL_IGDB_CLIENT_SECRET`,
`RADIAL_STEAMGRIDDB_API_KEY` env overrides. That direct-key path still exists
in `crates/media` but is disabled unless the hidden developer env
`RADIAL_MEDIA_DEV_OWN_KEYS=1` is set; it is not reachable from the UI and is
never used in release builds. Existing `Secrets.rs` files remain untracked
(`git ls-files crates/media/src/Secrets.rs` must return empty) and
`Secrets.example.rs` ships with empty `""` placeholders.

## Getting the Worker keys

- **IGDB / Twitch:** register a Twitch developer application at
  `dev.twitch.tv/console/apps` (redirect `http://localhost`, category *Game
  Integration*) to get a Client ID and Client Secret. IGDB is free for
  non-commercial use; commercial use requires a Twitch/IGDB partnership.
- **SteamGridDB:** the profile settings on steamgriddb.com provide an API key.

## Public distribution

- **Do not** embed IGDB/SteamGridDB keys in `Secrets.rs`, `wrangler.toml`, or
  any shipped file — anyone can extract them from a binary or a public Worker
  URL's abuse.
- Public releases ship empty `Secrets.rs` placeholders, exactly like
  `Secrets.example.rs`, and no key dialog. End users use the keyless ladder or
  the public Worker URL baked into the build.

## Distribution build checks

Set `RADIAL_DISTRIBUTION=1` (the release workflow sets it) before running
`build.ps1`. Two checks then run and fail the build on any hit:

1. `tools/check-distribution-secrets.ps1` inspects
   `crates/media/src/Secrets.rs` and fails if any compile-time key constant is
   non-empty; it reports only constant *names*.
2. `tools/check-committed-secrets.mjs` scans the repository for key-like
   strings (quoted/unquoted assignments to provider/Cloudflare variables and
   piped `wrangler secret put` values), ignoring placeholder/test values, and
   prints only `file:line:name` — never the value.

Local development builds without `RADIAL_DISTRIBUTION=1` are unaffected by
the distribution check, but `node tools/check-committed-secrets.mjs` can be
run manually at any time (it is also covered by
`tools/test-no-committed-secrets.mjs`).

## Rotation hygiene

- Treat any key that ever appeared in a commit, build artifact, screenshot,
  chat, log, or shared file as compromised and rotate it at Twitch and
  SteamGridDB.
- After rotating, re-run `proxy/DEPLOY.md` step 4 (stdin only, history
  disabled) and optionally delete the cached token:
  `npx wrangler kv key delete --binding TOKEN_KV twitch_app_token_v1`.
- `--media-health` and Settings status show only booleans/host names, never
  key values.

## Local data-store and transaction hygiene

The removed Network Path/SOCKS5 relay stack left legacy files
(`network_path.json`, `network_path_secrets.json`, `network_path_routes.json`)
on some machines. They are never parsed, read, written, or deleted by the
current app; status only reports whether they exist. Reserved data-store
filenames (`settings.json`, `features.json`, `library.json`, `guard.json`,
`keys.json`, `network_path.json`, `network_path_secrets.json`,
`network_path_routes.json`) are refused by `export_settings` and
`import_settings`.

- Lower the Ping! store errors returned to the UI are mapped to fixed
  non-secret categories (corrupt, busy/locked, or could not be written), and
  `json_store` lock/corrupt messages do not include file paths; other
  settings/features store errors are the OS/JSON error text from the locked
  atomic store and never include credential values.
- Cross-process transaction lock errors are fixed non-secret strings (`the
  data store is busy or locked; try again`, `the data store lock could not be
  acquired`, or a Windows error code) and the mutex name is
  `Local\RadialLauncher.SettingsTx.<sha256 of the canonical data directory>` —
  it contains no credentials or user secrets.
- Every settings writer (`get/set_launcher_settings`, `reset_media_install_id`,
  and the test-only DPAPI credential writer) holds the shared
  `settings_tx::lock_settings_transaction()` mutex and writes field-scoped
  values; no credential value is included in any error message or log.
- Do not commit, log, or share saved credential files; rotate credentials if a
  file or a memory dump is exposed. DPAPI compromise is out of scope.
