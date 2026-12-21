# Media API keys — setup and distribution rules

Radial Launcher works with **zero API keys**. IGDB and SteamGridDB are optional
enrichment only: when configured they can add artwork/metadata, and when
absent the keyless sources (Steam CDN, Wikipedia, local Xbox/`.url` art,
executable icons, cached images, and designed backdrops) keep working. There
is no hosted proxy and no paid API required at runtime.

When optional credentials are supplied, there are three supported sources,
applied in this precedence order (later wins):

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

## Getting optional keys

- **IGDB**: register a Twitch developer application at
  `dev.twitch.tv/console/apps` (redirect `http://localhost`, category
  *Game Integration*) to get a Client ID and Client Secret.
- **SteamGridDB**: profile settings on steamgriddb.com provide an API key.

Without keys the launcher still works: IGDB/SteamGridDB steps are skipped
and resolution falls back to Steam → Wikipedia → local artwork/designed
backdrops.

## Public distribution

- Do **not** embed personal IGDB/SteamGridDB keys in `Secrets.rs` (or any
  other shipped file) — anyone can extract them from the binary and abuse
  your quota; expect revocation.
- Public releases ship empty `Secrets.rs` placeholders, exactly like
  `Secrets.example.rs`. There is no hosted proxy: end users simply run the
  keyless ladder, or optionally enter their own keys in Settings (DPAPI).

## Distribution build check

Set `RADIAL_DISTRIBUTION=1` (the release workflow sets it) before running
`build.ps1`. The build then runs `tools/check-distribution-secrets.ps1`,
which inspects `crates/media/src/Secrets.rs` and fails the build if any
compile-time key constant is non-empty. The check reports only the constant
*names*; it never prints or logs key values. Local development builds
without `RADIAL_DISTRIBUTION=1` are unaffected. `git ls-files
crates/media/src/Secrets.rs` must return empty.

## Rotation hygiene

- Treat any key that ever appeared in a commit, build artifact, screenshot,
  or shared log as compromised and rotate it at Twitch/SteamGridDB.
- `SECRETS` values are never logged by the Rust launcher; diagnostics show
  only `configured` / `not configured`.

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
- DPAPI media-credential writes (`set_media_credentials_sync`) hold the shared
  `settings_tx::lock_settings_transaction()` cross-process named mutex and
  in-process mutex before the artwork configuration lock and update only
  credential keys through `json_store::update_json_object`; legacy `keys.json`
  cleanup runs last. No credential value is included in any error message or
  log.
- Do not commit, log, or share saved credential files; rotate credentials if a
  file or a memory dump is exposed. DPAPI compromise is out of scope.
