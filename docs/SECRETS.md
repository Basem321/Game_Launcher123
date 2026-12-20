# Media API keys — setup and distribution rules

Radial Launcher resolves artwork/trailers through IGDB and SteamGridDB.
Both need API credentials. There are three supported sources, applied in
this precedence order (later wins):

| Priority | Source | Where |
|---|---|---|
| 1 (lowest) | Compile-time defaults | `crates/media/src/Secrets.rs` (gitignored; copy `Secrets.example.rs` — both ship with empty `""` placeholders) |
| 2 | Environment variables | `RADIAL_IGDB_CLIENT_ID`, `RADIAL_IGDB_CLIENT_SECRET`, `RADIAL_STEAMGRIDDB_API_KEY` |
| 3 (highest) | Per-user settings | Settings dialog; stored DPAPI-encrypted in `%APPDATA%\RadialLauncher\settings.json` (`IgdbClientSecretEncrypted` / `SteamGridDbApiKeyEncrypted`, `dpapi:v1:` format) |

Notes:

- The Settings dialog is the recommended path for end users: keys are
  encrypted with Windows DPAPI for the current user and never written in
  plaintext. Leave a field blank to keep the saved value; use the "Clear"
  checkboxes to remove saved credentials.
- Environment variables are for CI/dev machines only. Blank values are
  ignored (they never clear a credential from a lower-priority source).
- Legacy plaintext `keys.json` next to `settings.json` is still read
  (read-only) when settings have no saved credential, matching the old
  C# loader's key names.
- `Secrets.rs` (and the C# archive's `Secrets.cs`) are developer-local
  files. They are gitignored and **must never be committed, copied into a
  release build artifact for distribution, or pasted into issues/PRs**.

## Getting keys

- **IGDB**: register a Twitch developer application at
  `dev.twitch.tv/console/apps` (redirect `http://localhost`, category
  *Game Integration*) to get a Client ID and Client Secret.
- **SteamGridDB**: profile settings on steamgriddb.com provide an API key.

Without keys the launcher still works: IGDB/SteamGridDB steps are skipped
and resolution falls back to Steam → Proxy → Wikipedia → local artwork.

## Public distribution requires a proxy

Ship **your own** keys only to yourself. If you distribute Radial Launcher
publicly:

- Do **not** embed personal IGDB/SteamGridDB keys in `Secrets.rs` (or any
  other shipped file) — anyone can extract them from the binary and abuse
  your quota; expect revocation.
- Instead deploy the optional media proxy (a small Cloudflare Worker; see
  `docs/PROXY.md`) holding the keys server-side, and point users' Media
  Proxy URL setting at it. With a proxy configured, end users need no keys
  at all.
- Builds made for public release should use empty `Secrets.rs`
  placeholders, exactly like `Secrets.example.rs`.

## Distribution build check

Set `RADIAL_DISTRIBUTION=1` (the release workflow sets it) before running
`build.ps1`. The build then runs `tools/check-distribution-secrets.ps1`,
which inspects `crates/media/src/Secrets.rs` and fails the build if any
compile-time key constant is non-empty. The check reports only the constant
*names*; it never prints or logs key values. Local development builds
without `RADIAL_DISTRIBUTION=1` are unaffected.

## Rotation hygiene

- Treat any key that ever appeared in a commit, build artifact, screenshot,
  or shared log as compromised and rotate it at Twitch/SteamGridDB.
- `SECRETS` values are never logged by the Rust launcher; diagnostics show
  only `configured` / `not configured`.

## Network Path secrets (SOCKS5 credentials)

The optional Network Path engine (technical controls in **Advanced → Network Path**;
the main-view **Lower the Ping!** switch currently runs only a local simulation
and diagnostics and never routes game traffic) can store SOCKS5
username/password pairs for a referenced relay profile. They follow the same
DPAPI rule:

- Stored only in `%APPDATA%\RadialLauncher\network_path_secrets.json` (schema
  version 1), as `dpapi:v1:` values under `secrets.<secret_ref>.socks_password`
  and optional `socks_username`. Values are written with DPAPI for the current
  user through `json_store::update_json_object`; unknown keys are preserved.
- `network_path.json` holds only the profile's `secret_ref` and label; it never
  contains usernames, passwords, or keys. Status/diagnostics/validation return
  only booleans such as `secret_configured` and never secret material.
- Corrupt or unsupported-version secrets files are rejected and never silently
  reset. Secret writes are gated by the opt-in `network_path_engine` flag;
  read-only status/diagnostics remain available when it is off. The
  `set_lower_ping_enabled` transaction never reads, writes, or logs secrets;
  its failure messages contain only non-secret save/rollback status, and the
  UI never displays secret material.
- Lower the Ping! store errors returned to the UI are mapped to fixed
  non-secret categories (corrupt, busy/locked, or could not be written), and
  `json_store` lock/corrupt messages no longer include file paths; other
  settings/features store errors are the OS/JSON error text from the locked
  atomic store and never include credential values. Cross-process transaction
  lock errors are fixed non-secret strings (`the data store is busy or locked;
  try again`, `the data store lock could not be acquired`, or a Windows error
  code) and the mutex name is `Local\RadialLauncher.SettingsTx.<sha256 of the
  canonical data directory>` — it contains no credentials or user secrets.
  `export_settings` and
  `import_settings` refuse paths that resolve to reserved launcher data-store
  files (`settings.json`, `features.json`, `library.json`, `guard.json`,
  `keys.json`, `network_path.json`, `network_path_secrets.json`,
  `network_path_routes.json`).
- DPAPI media-credential writes (`set_media_credentials_sync`) hold the shared
  `settings_tx::lock_settings_transaction()` cross-process named mutex and
  in-process mutex before the artwork configuration lock and update only
  credential keys through `json_store::update_json_object`; legacy `keys.json`
  cleanup runs last. No credential value is included in any error message or
  log.
- Do not commit, log, or share `network_path_secrets.json`; rotate credentials
  if the file or a memory dump is exposed. DPAPI compromise is out of scope.
