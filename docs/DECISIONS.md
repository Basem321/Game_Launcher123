# Architecture and Delivery Decisions

Short, durable records of choices that shape the codebase. Each entry states
the decision, why, and the boundary it imposes.

## D1 — Rust workspace with Tauri 2 UI (static HTML/CSS/JS)

Core contracts, discovery, media, network path, IPC, Guard, relay, steering,
and launcher UI are separate crates. `radial-core` has no Windows API
dependencies so policy/naming/wheel math tests run on Linux too. The UI uses
plain ES modules with no bundler; JS contract tests run with `node --test`.

## D2 — Game Guard stays process/network-telemetry based

Guard never installs a driver, never kills processes, never opens handles on
game/anti-cheat processes, and never changes game priority/affinity. Adaptive
actions are measurement-driven, journaled before apply, rolled back LIFO, and
fail closed when identity is unverifiable. Tuning stays disabled until
`tuning_gate.json` proves ≥3 randomized A/B runs and ≥10% p95 improvement.
Details: `docs/GUARD_DESIGN.md`.

## D3 — Lower the Ping! is opt-in, fail-open, IPv4 UDP only

No kernel driver, WinDivert, WFP, DLL injection, default-route/DNS/firewall
changes, or game-process access. Remote mode is gated by `lower_ping_remote`;
Wintun steering is gated by `lower_ping_steering` and runs in a separate
elevated helper that fails open and clears its own `/32` routes on any relay or
device failure. The launcher itself is never suspended; the game is never
touched. Details: `docs/LOWER_PING_DESIGN.md`.

## D4 — Authenticated relay instead of an open proxy

The relay authenticates clients with X25519 + HKDF + XChaCha20-Poly1305, pins
server fingerprints, enforces an explicit client allowlist and destination
policy, and bounds sessions/rates. Loopback local relays bind `127.0.0.1`/`::1`
only. The repository ships no live relay URL or key; hosting is owner work.

## D5 — Per-game anti-cheat consent, fail closed

Detected anti-cheat providers require an explicit per-game opt-in that
acknowledges every detected provider. A corrupt consent store fails closed for
detected games. Guard adaptive exclusions always win over any other rule and
treat the steering helper/relay as tunnel owners.

## D6 — Honest status labels; no automatic ping claims

Everything is BUILT / AUTO-TESTED / LIVE-PENDING / BLOCKED-OWNER / NOT DONE.
Automated tests never launch real games, use real accounts, or require admin.
No ping improvement is claimed until `lower_ping_results.json` contains
owner-run measurements. The UI says steering is experimental, runs in a helper,
fails open, and does not guarantee lower ping.

## D7 — Conservative auto-update: check-only, signed, staged

`auto_update.json` defaults `auto_update_check` to false. Manifests are
Ed25519-verified against `assets/data/update_pubkey.txt` (placeholder
`REPLACE_ME` refuses to run), installers are SHA-256-checked, downloads require
explicit confirmation, nothing is installed or executed silently, and the
previous staged installer is kept for rollback. Signing key generation is
owner work; the release workflow skips manifest publishing when
`RADIAL_UPDATE_SIGNING_KEY` is absent.

## D8 — Keyless artwork first, optional keys only as enrichment

Portrait ladder: `library_600x900.jpg` → `capsule_616x353.jpg` → `header.jpg`.
Wide hero ladder: `library_hero.jpg` → first 3 `screenshots[].path_full` →
`background_raw` → `page_bg_generated_v6b.jpg` → `header.jpg` last; logo is
`logo.png`. Every candidate is validated (HTTP 200, magic bytes, dimensions
width ≥ 1280 & ratio ≥ 1.3, 20 MB cap) and downloaded anonymously through the
allowlisted redirect-revalidated path. Non-Steam local art reads Xbox
`MicrosoftGame.Config` splash/logo assets and `.url` `IconFile` entries.

## D9 — Designed backdrops instead of empty states

When no validated wide image exists, the UI shows a blurred portrait, an
icon/logo on an accent + deterministic-hue gradient, or initials on a
deterministic hue gradient. It never shows a bare "No game artwork available"
message while any cover/logo/icon exists.

## D10 — Short backoff for transient artwork errors

429/5xx/network/invalid failures back off 2 → 5 → 15 min, capped at 1 hour;
`Retry-After` (seconds or HTTP date) is honored up to the same cap. Only a
definitive 404/410 may be remembered for 24 hours. 429 and network errors
never get the 24-hour cache. A spacing limiter prevents request bursts.

## D11 — Secrets never ship in distribution builds

Public distribution uses empty `Secrets.rs` placeholders and the optional media
proxy. `RADIAL_DISTRIBUTION=1` runs `tools/check-distribution-secrets.ps1`,
which fails the build if compile-time keys are non-empty and reports only
constant names. Per-user credentials are DPAPI-encrypted; diagnostics show
booleans only.

## D12 — Documentation set is curated, not archival

Old phase/build reports were removed from the tree (preserved in git tag
`archive/docs-pre-cleanup`). The maintained set is README, AGENTS.md, LICENSE,
and `docs/{ARCHITECTURE,CODEMAP,GUARD_DESIGN,LOWER_PING_DESIGN,STATUS,DECISIONS,EVIDENCE,LIVE_CHECKLIST,SECRETS,PROXY,ZERO_API_KEY_EXPERIENCE,RELEASING,RELAY_SETUP,AUTO_UPDATE_DESIGN,NOTICE,ICON_SYSTEM,AUDIO_INTEGRATION}.md`.
`tools/check-doc-links.mjs` runs in CI.

## D13 — Owner decisions carried over from the removed reports

The following owner decisions were approved on 2026-12-09 (or 2026-12-14 where
noted) and stay in force after the documentation cleanup:

| ID | Decision | Current implementation |
|---|---|---|
| N-04 | Auto-update design approved before any network download/execution; conservative by default | Implemented behind `auto_update_check` (default false) in Phase 4: Ed25519 manifest, SHA-256 installer, explicit confirmation, staging + previous rollback; signing key is owner work (`docs/AUTO_UPDATE_DESIGN.md`). |
| N-08 | Library-only Guard activation needs two signals | `in_discovered_library = +3`, `activation_threshold` defaults to `4` (configurable in `guard.json`). |
| N-09 | No `TH32CS_SNAPMODULE` snapshots on candidate processes by default | `check_graphics_dll = false` by default in `guard.json`. |
| N-10 | `AddUserProtected`/`AddUserThrottle` stay CLI-only | Blocked at `agent_pipe_server.rs`; not exposed in the launcher UI. |
| N-15 | UI logo/icon trademark review | Left unchanged; safe default kept. |
| N-17 | Collections wheel UX | Current Rust UX kept (collections cycled on the wheel). |
| A-OWNER-01 | Adaptive Bandwidth Guard defaults | No kill path; browser suspend only for a proven `network.mojom.NetworkService`; tuning disabled until the calibration gate passes; no EEE/NIC power-saving changes; first-suspension notice on; ping target `1.1.1.1` configurable; `adaptive_memory.json` capped at 200 entries. |
| GC-01 | Interactive Guard controls in the launcher UI (2026-12-14) | Guard Start/Stop/Protect/Restore/profile commands exist; Start/Restore/Protect/profile gated on `guard_controls`; Stop is never gated. |
| GC-02 | Nine core feature flags locked on (2026-12-14, supersedes GC-01's explicit-false wording) | `use_tauri_launcher`, `accent_per_game`, `playtime_lastplayed`, `pin_collections`, `hotkey_search`, `tray_single_instance`, `welcome_first_run`, `xinput`, `guard_controls` are forced `true` on load/save and hidden from Settings; the remaining flags (`images_per_slice`, `themes_json`, `cinematic_mode`, `settings_export_import`, `network_path_engine`, `lower_ping_remote`, `lower_ping_steering`) stay opt-in. |
| AUTH-1 / AUTH-2 / AUTH-3 | Real Lower Ping path granted; Wintun allowed only behind `lower_ping_steering` (default false) in a separate elevated helper; obsolete docs may be deleted | Implemented in `crates/relay`, `crates/steering`, and the Phase 7 cleanup (tag `archive/docs-pre-cleanup`). |
