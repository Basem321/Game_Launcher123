# Live Checklist (Owner-Run)

Everything below is **LIVE-PENDING** or **BLOCKED-OWNER** until the owner runs
it. Automated tests never launch real games, use real accounts, request admin,
or claim ping improvement. Record results with dates and machine details.

> No ping improvement is claimed until `lower_ping_results.json` contains
> owner-run measurements.

## Approvals and safety rules

- Live/admin/anti-cheat runs require explicit owner approval recorded in this
  file before running. Do not test on a machine with active anti-cheat
  sessions you cannot interrupt.
- Never test with kernel drivers, WinDivert, WFP, DLL injection, game memory
  access, default-route/DNS/firewall changes, or game process handles.
- Keep secrets out of logs, screenshots, issues, and commits.

## BLOCKED-OWNER (needs an owner asset/account/decision)

| Item | Status | What the owner must do |
|---|---|---|
| Rotate IGDB / SteamGridDB API keys | BLOCKED-OWNER | Treat any key ever committed, built into a local `Secrets.rs`, or shared as compromised; rotate at Twitch/SteamGridDB. Keep `crates/media/src/Secrets.rs` empty for distribution builds (`RADIAL_DISTRIBUTION=1` enforces this). |
| Deploy media proxy | BLOCKED-OWNER | Run `proxy/deploy.ps1` in your own Cloudflare account (see `proxy/README.md`), upload `IGDB_CLIENT_ID`, `IGDB_CLIENT_SECRET`, `STEAMGRIDDB_API_KEY` (and optional `RADIAL_PROXY_TOKEN`), then set Media Proxy URL in Settings or pass `-MediaProxyUrl` to `installer/install.ps1`. |
| Generate auto-update signing key | BLOCKED-OWNER | Generate an Ed25519 keypair outside the repo, store the private key as the `RADIAL_UPDATE_SIGNING_KEY` repository secret (base64url 32- or 64-byte key), and commit the public key to `assets/data/update_pubkey.txt` (currently `REPLACE_ME`, which makes auto-update refuse to run). `cargo run -p release-sign -- pubkey` prints the public key from the env var without printing the private key. |
| Code-signing certificate | BLOCKED-OWNER | Provide `SIGNING_PFX_BASE64`, `SIGNING_PFX_PASSWORD` (and optional `SIGNING_TIMESTAMP_URL`) so the release workflow signs `Setup.exe` and staged binaries. |
| Host a relay server | BLOCKED-OWNER | Rent a VPS or container host, build/run `radial-relay serve` with `relay.toml` + `authorized_clients.toml` (see `docs/RELAY_SETUP.md`), generate keys with `radial-relay keygen`, add clients with `add-client`, and share `radial-relay://KEY@host:port` links. The repository ships no live relay URL or key. |

## LIVE-PENDING checks

### 1. Real Lower Ping A/B measurement (writes `lower_ping_results.json`)

1. Deploy/start a relay and import + confirm its link in **Advanced → Lower the
   Ping!** (type the fingerprint).
2. Run `scripts/user/lower-ping-ab.ps1 -TargetHost <game-server> -TargetPort <udp-port>`
   (or `launcher-ui.exe --lower-ping-ab <host:port> --samples 300`) against a
   real UDP echo endpoint you control or an approved game server.
3. Confirm the report is appended to `%APPDATA%\RadialLauncher\lower_ping_results.json`.
4. Only then may a ping claim cite those records. Otherwise state: no ping
   improvement is claimed.

### 2. Wintun steering on an approved machine

1. Confirm `lower-ping-helper.exe` and Authenticode-valid `wintun.dll` are
   staged next to the launcher (from `build.ps1` / installer).
2. Enable `lower_ping_remote`, `lower_ping_steering`, a confirmed peer, and
   per-game consent for a non-anti-cheat game first.
3. Start steering from **Advanced → Lower the Ping!**; approve the elevation
   prompt; run `scripts/elevated/verify-steering.ps1` and confirm adapter
   `10.66.0.2/24`, `/32` routes metric 5, and that Stop restores routes.
4. Kill the relay mid-session and confirm fail-open: routes removed, traffic
   returns to the direct path, no crash.
5. Only then test an anti-cheat-protected game with explicit per-game consent.

### 3. Real game session record

Run `scripts/user/game-session.ps1 -OutFile <path>` around an approved game
session and confirm it emits JSON with `status=LIVE-PENDING` fields updated by
the owner's observations (`gameplayMemory`, `pingAbStatus`).

### 4. Guard adaptive calibration

Run the user scripts `scripts/user/adaptive-rtt.ps1`,
`adaptive-load.ps1`, `adaptive-calibrate.ps1`, and `adaptive-tuning-ab.ps1`;
write tuning gate only via `scripts/admin/calibrate-tuning.ps1`. Record
results here and in `docs/GUARD_DESIGN.md` decisions; tuning stays disabled
until ≥3 randomized A/B runs prove ≥10% p95 improvement.

### 5. Clean-VM installer and service hardening

Install `dist\Setup.exe` on a clean Windows 10/11 VM without a developer
shell. Run `installer/install.ps1 -HardenService` once and confirm the service
starts, Guard still operates, and `installer/uninstall.ps1` restores the SID
type before removal.

### 6. Media health on a real library

Build the launcher, run `scripts/user/media-health.ps1 -OutFile media-health.json`,
and confirm: library count matches, hero cache fills for Steam games with
wide art, designed backdrops appear for games without wide art, and
`heroRetries` shows short backoff (not 24h) for any 429/network failure.

### 7. Auto-update end-to-end (after signing key exists)

Publish a test tag with `RADIAL_UPDATE_SIGNING_KEY` set, confirm
`update_manifest.json` is attached, enable `auto_update_check` in
`auto_update.json`, run **check now**, and verify staging requires explicit
confirmation and rollback restores `updates/previous/Setup.exe`.

## Approval log

| Date | Owner approval | Scope | Result |
|---|---|---|---|
| — | — | — | — |
