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

## Rotation hygiene

- Treat any key that ever appeared in a commit, build artifact, screenshot,
  or shared log as compromised and rotate it at Twitch/SteamGridDB.
- `SECRETS` values are never logged by the Rust launcher; diagnostics show
  only `configured` / `not configured`.
