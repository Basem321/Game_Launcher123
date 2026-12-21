# Live Checklist (Owner-Run)

Everything below is **LIVE-PENDING** or **BLOCKED-OWNER** until the owner runs
it. Automated tests never launch real games, use real accounts, request admin,
or claim ping improvement. Record results with dates and machine details.

The app is 100% local and $0 cost (`D-LOCAL-ONLY`): there is no VPS, relay
server, hosted proxy, kernel driver, or paid certificate to deploy.

> **No base ISP or server ping improvement is claimed.** Local Anti-Spike Mode
> only coordinates with RadialGuard to reduce local spikes from background
> processes on this PC.

## Approvals and safety rules

- Live/admin/anti-cheat runs require explicit owner approval recorded in this
  file before running. Do not test on a machine with active anti-cheat
  sessions you cannot interrupt.
- Never test with kernel or TUN/TAP drivers, WinDivert, Npcap, WFP callouts,
  DLL injection, game-memory access, default-route/DNS/firewall changes,
  adapter resets, or game process handles.
- Keep secrets out of logs, screenshots, issues, and commits.
- Automated tests must never launch a real game or test live against VALORANT,
  EAC, or BattlEye titles.

## BLOCKED-OWNER (optional owner assets only)

| Item | Status | What the owner must do |
|---|---|---|
| Rotate IGDB / SteamGridDB API keys (only if ever reused) | BLOCKED-OWNER | Treat any key ever committed, built into a local `Secrets.rs`, or shared as compromised; rotate at Twitch/SteamGridDB. Keep `crates/media/src/Secrets.rs` empty/untracked for distribution builds (`RADIAL_DISTRIBUTION=1` enforces this). The app needs no keys at all. |
| Generate auto-update signing key (optional, free local) | BLOCKED-OWNER | Generate an Ed25519 keypair outside the repo with the free local `crates/release-sign` tool, store the private key as the `RADIAL_UPDATE_SIGNING_KEY` repository secret (base64url 32- or 64-byte key), and commit the public key to `assets/data/update_pubkey.txt` (currently `REPLACE_ME`, which makes auto-update refuse to run). `cargo run -p release-sign -- pubkey` prints the public key from the env var without printing the private key. |

No runtime deployment, VPS, proxy, driver, or paid certificate is required.

## LIVE-PENDING checks (free local)

### 1. Local Anti-Spike Mode with Guard

1. Install the free local build and confirm the `RadialGuard` service is
   running. Turn on **Lower the Ping!** and confirm the UI reaches
   **Active (Local Anti-Spike)**; stop Guard and confirm it shows **Needs
   Guard**, never Active.
2. With a game running, use `scripts/user/ping-ab.ps1 -Target 1.1.1.1 -Label
   guard-on` and again with Guard off (`-Label guard-off`) to record local ICMP
   latency/jitter/loss statistics. Do not claim base ISP/server ping
   improvement; record only observed local spike behavior.
3. Confirm a detected anti-cheat game shows **Blocked by anti-cheat policy**
   until explicit per-game consent is acknowledged in the game menu dialog,
   and that withdrawal works.

### 2. Real game session record

Run `scripts/user/game-session.ps1 -OutFile <path>` around an approved game
session and confirm it emits JSON with `status=LIVE-PENDING` fields updated by
the owner's observations (`gameplayMemory`, `pingAbStatus`).

### 3. Guard adaptive calibration (free local, optional)

Run the user scripts `scripts/user/adaptive-rtt.ps1`,
`adaptive-load.ps1`, `adaptive-calibrate.ps1`, and `adaptive-tuning-ab.ps1`;
write tuning gate only via `scripts/admin/calibrate-tuning.ps1`. Record
results here and in `docs/GUARD_DESIGN.md` decisions; tuning stays disabled
until ≥3 randomized A/B runs prove ≥10% p95 improvement.

### 4. Clean-VM installer and service hardening

Install `dist\Setup.exe` on a clean Windows 10/11 VM without a developer
shell. Run `installer/install.ps1 -HardenService` once and confirm the service
starts, Guard still operates, and `installer/uninstall.ps1` restores the SID
type before removal. Verify `dist\SHA256SUMS.txt` matches the installer hash.

### 5. Media health on a real library

Build the launcher, run `scripts/user/media-health.ps1 -OutFile media-health.json`,
and confirm: library count matches, hero cache fills for Steam games with
wide art, designed backdrops appear for games without wide art, and
`heroRetries` shows short backoff (not 24h) for any 429/network failure.

### 6. Auto-update end-to-end (optional, after free local key exists)

Publish a test tag with `RADIAL_UPDATE_SIGNING_KEY` set, confirm
`update_manifest.json` is attached, enable `auto_update_check` in
`auto_update.json`, run **check now**, and verify staging requires explicit
confirmation and rollback restores `updates/previous/Setup.exe`.

## Approval log

| Date | Owner approval | Scope | Result |
|---|---|---|---|
| — | — | — | — |
