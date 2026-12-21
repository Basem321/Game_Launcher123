# Architecture and Delivery Decisions

Short, durable records of choices that shape the codebase. Each entry states
the decision, why, and the boundary it imposes.

## D-LOCAL-ONLY — 100% local, $0 cost, zero kernel drivers (2026-12-21)

**Owner decision (final, overrides earlier prompts):** the project is
permanently 100% local and free to run.

- **Removed permanently:** VPS/remote relay hosting, the standalone
  `radial-relay` server and remote relay client mode, Wintun and all elevated
  traffic-steering helpers (`lower-ping-helper`), paid code-signing
  certificates, the first hosted media-proxy deployment, and any paid API
  required at runtime. *(The media metadata Worker was later reintroduced on
  the Cloudflare free plan by the owner's explicit request — see `D15`; the
  rest of `D-LOCAL-ONLY` stays in force.)*
- **Removed code:** `crates/relay/`, `crates/steering/`,
  `crates/network-path/src/{remote,relay,routes,simulation,probing,protocol,multipath}/`,
  launcher remote/steering/route/simulator commands and stores, their
  permission TOMLs, the relay UI panel, `docs/RELAY_SETUP.md`,
  `scripts/user/lower-ping-ab.ps1`, and
  `scripts/elevated/verify-steering.ps1`.
- **Still forbidden with zero exceptions:** custom kernel drivers, WinDivert,
  Npcap, WFP callouts, DLL injection, API hooking, reading/writing game memory,
  `OpenProcess` on any game or anti-cheat process, changing default routes/DNS/
  firewall rules, adapter resets, launching real games in automated tests, and
  live testing against VALORANT, EAC, or BattlEye titles.
- **Kept:** Local Anti-Spike Mode (`Lower the Ping!`), RadialGuard, per-game
  anti-cheat consent, read-only local adapter diagnostics, keyless artwork,
  free auto-update (optional local Ed25519 signing), and free local releases
  with `SHA256SUMS.txt`.
- **Backward compatibility:** saved `settings.json`/`features.json` files that
  still contain removed keys (`lower_ping_remote`, `lower_ping_steering`,
  `MediaProxyUrl`, etc.) load without crashing; unknown keys are ignored and
  preserved on field-scoped writes.
- **Linux CI:** the `linux-pure` job keeps `cargo fmt`, clippy and tests for
  `radial-core` and `radial-network-path` only. Both crates remain
  Windows-API-free on Linux (`radial-network-path` returns a structured
  `UnsupportedPlatform` error from `enumerate_adapters`), so the job stays
  useful without the removed relay/steering crates.

## D1 — Rust workspace with Tauri 2 UI (static HTML/CSS/JS)

Core contracts, discovery, media, read-only network diagnostics, IPC, Guard,
release signing, and launcher UI are separate crates. `radial-core` has no
Windows API dependencies so policy/naming/wheel math tests run on Linux too.
The UI uses plain ES modules with no bundler; JS contract tests run with
`node --test`.

## D2 — Game Guard stays process/network-telemetry based

Guard never installs a driver, never kills processes, never opens handles on
game/anti-cheat processes, and never changes game priority/affinity. Adaptive
actions are measurement-driven, journaled before apply, rolled back LIFO, and
fail closed when identity is unverifiable. Tuning stays disabled until
`tuning_gate.json` proves ≥3 randomized A/B runs and ≥10% p95 improvement.
Details: `docs/GUARD_DESIGN.md`.

## D3 — Lower the Ping! is Local Anti-Spike Mode only

No kernel driver, Wintun, WinDivert, WFP, DLL injection, remote relay, VPS,
route/DNS/firewall change, traffic simulation, or game-process access exists.
`Lower the Ping!` is a local switch that coordinates with RadialGuard to reduce
ping spikes/jitter/bufferbloat from background apps on the same PC. It never
claims a base ISP/server ping improvement. Details:
`docs/LOWER_PING_DESIGN.md`.

## D4 — Superseded: authenticated relay instead of an open proxy

The former `radial-relay` server and RNP1 protocol were removed by
`D-LOCAL-ONLY`. No relay server, remote peer, link import, or hosted proxy
ships or is supported; the repository has no remote networking dependency.

## D5 — Per-game anti-cheat consent, fail closed

Detected anti-cheat providers require an explicit per-game opt-in that
acknowledges every detected provider. A corrupt consent store fails closed for
detected games. Guard adaptive exclusions always win over any other rule and
treat VPN/tunnel owners as excluded. Consent keeps the legacy filename
`lower_ping_remote.json` so existing stores and Guard's read-only policy keep
working; legacy keys such as `peer` are ignored.

## D6 — Honest status labels; no automatic ping claims

Everything is BUILT / AUTO-TESTED / LIVE-PENDING / BLOCKED-OWNER / NOT DONE.
Automated tests never launch real games, use real accounts, or require admin.
No base ISP or server ping improvement is claimed. The UI says Local
Anti-Spike Mode is a local switch only, depends on Guard for `Active`, uses no
driver/relay/route change, and may reduce local spikes caused by background
processes on the same PC.

## D7 — Conservative auto-update: check-only, signed, staged

`auto_update.json` defaults `auto_update_check` to false. Manifests are
Ed25519-verified against `assets/data/update_pubkey.txt` (placeholder
`REPLACE_ME` refuses to run), installers are SHA-256-checked, downloads require
explicit confirmation, nothing is installed or executed silently, and the
previous staged installer is kept for rollback. Signing key generation is
optional owner work using the free local `crates/release-sign` tool; the
release workflow skips manifest publishing when `RADIAL_UPDATE_SIGNING_KEY` is
absent.

## D8 — Keyless artwork fallback, IGDB first via the Worker (updated 2026-12-21)

Resolver order: IGDB via the online media Worker (metadata, portrait cover
`t_cover_big_2x`, wide artworks/screenshots `t_1080p`) → SteamGridDB via the
Worker (extra heroes/grids/logos on `cdn.steamgriddb.com` /
`cdn2.steamgriddb.com` only) → keyless Steam → per-field best image by
validated resolution and aspect ratio → Wikipedia only when still no image →
local fallback/designed backdrop. Keyless portrait ladder:
`library_600x900.jpg` → `capsule_616x353.jpg` → `header.jpg`. Wide hero
ladder: `library_hero.jpg` → first 3 `screenshots[].path_full` →
`background_raw` → `page_bg_generated_v6b.jpg` → `header.jpg` last; logo is
`logo.png`. Every candidate is validated (HTTP 200, magic bytes, dimensions:
portrait ≥200×300 & `h > w`; wide width ≥ 1280 & ratio ≥ 1.3; 20 MB cap) and
downloaded anonymously through the allowlisted redirect-revalidated path.
Non-Steam local art reads Xbox `MicrosoftGame.Config` splash/logo assets and
`.url` `IconFile` entries. No key dialog exists in the UI.

## D9 — Designed backdrops instead of empty states

When no validated wide image exists, the UI shows a blurred portrait, an
icon/logo on an accent + deterministic-hue gradient, or initials on a
deterministic hue gradient. It never shows a bare "No game artwork available"
message while any cover/logo/icon exists.

## D10 — Short backoff for transient artwork errors

429/5xx/network/invalid failures back off 2 → 5 → 15 min, capped at 1 hour;
`Retry-After` (seconds or HTTP date) is honored up to the same cap. Only a
definitive 404/410 may be remembered for 24 hours. 429 and network errors
never get the 24-hour cache. A spacing limiter prevents request bursts. The
media resolver failure cache remembers transient failures (network/429/503)
for at most 2 hours; Worker calls use an 8 s timeout, up to 3 jittered
retries (250 ms base, `Retry-After` ≤5 s) and a 10-minute circuit breaker
after 3 consecutive failures.

## D11 — Secrets never ship in distribution builds (updated 2026-12-21)

Provider keys exist only as encrypted Worker secrets (`wrangler secret put`).
The launcher ships no key and has no key dialog; public distribution uses
empty `Secrets.rs` placeholders. `RADIAL_DISTRIBUTION=1` runs
`tools/check-distribution-secrets.ps1` (fails if compile-time keys are
non-empty, reports only constant names) and
`tools/check-committed-secrets.mjs` (fails on any committed key-like string,
prints only `file:line:name`). The legacy DPAPI/own-key path is developer-only
behind `RADIAL_MEDIA_DEV_OWN_KEYS=1`; diagnostics show booleans only.
`crates/media/src/Secrets.rs` stays untracked (`git ls-files` must return
empty).

## D12 — Documentation set is curated, not archival

Old phase/build reports were removed from the tree (preserved in git tag
`archive/docs-pre-cleanup`). The maintained set is README, AGENTS.md, LICENSE,
and `docs/{ARCHITECTURE,CODEMAP,GUARD_DESIGN,LOWER_PING_DESIGN,STATUS,DECISIONS,EVIDENCE,LIVE_CHECKLIST,SECRETS,ZERO_API_KEY_EXPERIENCE,RELEASING,AUTO_UPDATE_DESIGN,NOTICE,ICON_SYSTEM,AUDIO_INTEGRATION,PROXY}.md`.
`tools/check-doc-links.mjs` runs in CI. `docs/RELAY_SETUP.md` was deleted by
`D-LOCAL-ONLY`; `docs/PROXY.md` now documents the media metadata Worker from
`D15`.

## D13 — Owner decisions carried over from the removed reports

The following owner decisions were approved on 2026-12-09 (or 2026-12-14 where
noted) and stay in force after the documentation cleanup:

| ID | Decision | Current implementation |
|---|---|---|
| N-04 | Auto-update design approved before any network download/execution; conservative by default | Implemented behind `auto_update_check` (default false): Ed25519 manifest, SHA-256 installer, explicit confirmation, staging + previous rollback; signing key is optional owner work (`docs/AUTO_UPDATE_DESIGN.md`). |
| N-08 | Library-only Guard activation needs two signals | `in_discovered_library = +3`, `activation_threshold` defaults to `4` (configurable in `guard.json`). |
| N-09 | No `TH32CS_SNAPMODULE` snapshots on candidate processes by default | `check_graphics_dll = false` by default in `guard.json`. |
| N-10 | `AddUserProtected`/`AddUserThrottle` stay CLI-only | Blocked at `agent_pipe_server.rs`; not exposed in the launcher UI. |
| N-15 | UI logo/icon trademark review | Left unchanged; safe default kept. |
| N-17 | Collections wheel UX | Current Rust UX kept (collections cycled on the wheel). |
| A-OWNER-01 | Adaptive Bandwidth Guard defaults | No kill path; browser suspend only for a proven `network.mojom.NetworkService`; tuning disabled until the calibration gate passes; no EEE/NIC power-saving changes; first-suspension notice on; ping target `1.1.1.1` configurable; `adaptive_memory.json` capped at 200 entries. |
| GC-01 | Interactive Guard controls in the launcher UI (2026-12-14) | Guard Start/Stop/Protect/Restore/profile commands exist; Start/Restore/Protect/profile gated on `guard_controls`; Stop is never gated. |
| GC-02 | Nine core feature flags locked on (2026-12-14, supersedes GC-01's explicit-false wording) | `use_tauri_launcher`, `accent_per_game`, `playtime_lastplayed`, `pin_collections`, `hotkey_search`, `tray_single_instance`, `welcome_first_run`, `xinput`, `guard_controls` are forced `true` on load/save and hidden from Settings; the remaining flags (`images_per_slice`, `themes_json`, `cinematic_mode`, `settings_export_import`, `network_path_engine`) stay opt-in. |
| AUTH-1 / AUTH-2 / AUTH-3 | Real Lower Ping path and obsolete-doc cleanup | Superseded by `D-LOCAL-ONLY`: the remote relay and Wintun steering stack was removed; Local Anti-Spike Mode and the Phase 7 cleanup (tag `archive/docs-pre-cleanup`) remain. |

## D14 — Unsafe inventory is generated and enforced (2026-12-20)

The old hand-written unsafe ledger was removed with the obsolete reports. It is
replaced by `docs/UNSAFE_INVENTORY.md`, generated by
`tools/gen-unsafe-inventory.mjs` from a lexical scan of every `.rs` file under
`crates/` (comments, strings, raw strings, and char literals stripped;
occurrences classified as fn/impl/trait/extern-block/block and grouped by
enclosing function). `node tools/gen-unsafe-inventory.mjs --check` fails when
the file is stale and runs in both CI jobs. Regenerate with
`node tools/gen-unsafe-inventory.mjs` after adding or removing `unsafe`.

Owner review follow-up (2026-12-20, updated 2026-12-21):

- `ed25519-dalek` 3.0 / `curve25519-dalek` 5.1 remain for auto-update manifest
  verification; `x25519-dalek` and the RNP1 relay stack were removed by
  `D-LOCAL-ONLY`. `cargo tree -i chrono` prints nothing (the unmaintained
  `chrono` entry remains only as an optional `serde_with` dependency in
  `Cargo.lock`, absent from every resolved feature graph, and is not ignored
  in `deny.toml`); `cargo deny check` passes advisories, bans, licenses, and
  sources.
- Guard-dependent `Active` state: `guard_probe.rs` probes `RadialGuard`
  read-only (`OpenSCManagerW`/`OpenServiceW`/`QueryServiceStatusEx`,
  `SERVICE_RUNNING` only); the UI shows **Needs Guard** and never Active while
  the service is not running.
- `build.ps1` no longer downloads or stages any DLL or helper binary; it builds
  the workspace, stages the four launcher/Guard executables, and compiles
  `dist\Setup.exe` when Inno Setup 6 is present.

## D15 — IGDB-first online media service on the Cloudflare free plan (2026-12-21)

**Owner request (explicit, supersedes the "no hosted media proxy" part of
`D-LOCAL-ONLY` for this one component):** give the launcher IGDB metadata and
artwork without shipping keys.

- **What is allowed:** one Cloudflare Worker (`proxy/`, Workers free plan) that
  holds `TWITCH_CLIENT_ID`, `TWITCH_CLIENT_SECRET`, and
  `STEAMGRIDDB_API_KEY` as encrypted secrets and exposes normalized GET
  endpoints (`/v1/health`, `/v1/match`, `/v1/game/{id}`, `/v1/sgdb/match`,
  `/v1/sgdb/art/{id}`). Durable cache in D1, hot cache in the Cache API,
  Twitch token in KV (1,000 KV writes/day limit), and SQLite-backed Durable
  Objects for global upstream gates and daily budgets. Still $0: no VPS, no
  relay, no kernel driver, no paid certificate, no paid API.
- **What stays forbidden:** game traffic through any proxy/relay, provider
  keys in the client, key dialogs in the UI, secret values in files/logs/
  commits, and any paid Cloudflare plan feature.
- **Client contract:** IGDB first via the Worker → SGDB via the Worker → keyless
  Steam → best-image selection → Wikipedia → local fallback. Fail-open on any
  Worker problem; "Use online media service" toggle (default on) with a
  one-line disclosure; empty Worker URL silently disables the online source;
  attribution shown in Settings and the hero view.
- **Deploy state:** deployed and live-verified on 2026-12-21 at
  `https://radial-media.kmr402050.workers.dev` (D1 `radial-media-cache` +
  migration applied remotely, KV `TOKEN_KV`, three secrets set via
  `wrangler secret put`; ids in `proxy/wrangler.toml`). Smoke results and the
  429 burst finding are recorded in `docs/PROXY.md` → Measured results and
  `proxy/smoke.json`; the URL is baked into the release build. Still owner work:
  rotate the three keys and optionally raise `RATE_LIMIT_PER_IP`.
