# Agent Guide: Radial Launcher

Fortnite-style radial game launcher in Rust (Tauri 2 UI + WebView2). Designed for low-token AI comprehension. The former C# implementation lives only in the `archive/csharp-final` branch and `csharp-final` tag; data-file schemas remain compatible with it.

## Essential Commands
- Build: `cargo build --workspace --release` (must always have 0 errors, 0 new warnings)
- Test: `cargo test --workspace --release` (486 tests must all pass)
- Clippy: `cargo clippy --workspace --all-targets -- -D warnings`
- Format check: `cargo fmt --all -- --check`
- Release build + installer staging: `powershell -ExecutionPolicy Bypass -File .\build.ps1` (produces `dist\stage\` and, when Inno Setup 6 is present, `dist\Setup.exe`)

## Directory Structure
- `crates/core/`: Pure contracts, models, naming, parsing, wheel math, and Guard policy/journal logic. Zero Windows API dependencies.
- `crates/discovery/`: Scans local launchers (`Providers/`) and resolves duplicates. Only depends on Core (+ read-only registry/ShellLink helpers).
- `crates/media/`: Resolves artwork and metadata via the ordered source pipeline (Steam → Proxy → IGDB → SteamGridDB → Wikipedia → Local), cache, and failure tracking. No UI dependencies.
- `crates/network-path/`: Independent user-mode Network Path engine (loopback-only direct/SOCKS5 relay, `RNP1` AEAD protocol, bounded multipath/simulation, read-only IP Helper adapters, journaled host-route ownership). No Guard policy dependency or UI types.
- `crates/ipc/`: Framed Named Pipe protocol between launcher, agent, CLI, and service.
- `crates/guard-service/`, `crates/guard-agent/`, `crates/guard-cli/`: Optional Rust Game Guard service (LocalSystem), user-session agent, and CLI.
- `crates/launcher-ui/`: Tauri launcher UI (static HTML/CSS/JS in `ui/`, no bundler), tray/hotkey, voice, gamepad, sounds.
- `installer/`: `RadialSetup.iss` (single Setup.exe) plus `install.ps1`/`uninstall.ps1` (service, ACLs, per-user Run/shell keys) reused by the setup.
- `assets/`: Shared data files used by Rust code (`name_filters.json`, `data/*.json`) and the app icon.
- `docs/`: Architecture (`ARCHITECTURE.md`), codemap (`CODEMAP.md`, regenerate with `tools/gen-codemap.ps1`), parity report (`PARITY_REPORT.md`), secrets (`SECRETS.md`), Network Path design/report (`NETWORK_PATH_ENGINE_DESIGN.md`, `NETWORK_PATH_ENGINE_REPORT.md`), and historical build reports.
- `tests/fixtures/`: Neutral JSON fixtures shared by the Rust test suites. Never put real game titles, AppIDs, or secrets in fixtures.

## Adaptive Bandwidth Guard (v3)

- Lives entirely in `crates/guard-service/src/adaptive/` plus `engine/adaptive_engine.rs` and `engine/adaptive_actuate.rs`; `radial-core` stays Windows-free.
- Signals: gateway/internet/game RTT (1 s sampling, median of last 5) and per-process ETW 3 s/10 s tx/rx plus UDPv6. Identity is `start_time` + image path; unverifiable means untouched.
- Active audio PIDs and the foreground window come from `guard-agent` via `Request::SessionContext` (`crates/ipc/src/session_context.rs`, `guard-agent/src/session_report.rs`), because a session-0 service cannot read them. The service accepts a report only from the installed `guard-agent.exe` in the active console session (session from the pipe, never the payload), keeps it fresh for 5 s, and uses it as exclusion inputs only. A fresh report replaces the session-0 probe instead of merging with it.
- `ProtectedList` deny list always wins. VPN/tunnel owners, active audio sessions (including the in-session agent report), foreground owner, services, other sessions, security tools, and browsers (except a proven `network.mojom.NetworkService`) are excluded. The launcher gets TCP-only throttle only; it is never suspended. The game is never opened, suspended, throttled, or re-prioritized.
- Every mutation is journaled before apply and rolled back LIFO. Tuning (DSCP 46/8, `TcpAckFrequency=1`, `CPMINCORES=100` on AC) stays disabled until `%ProgramData%\RadialGuard\tuning_gate.json` proves ≥3 randomized A/B runs and ≥10% p95 improvement.
- Never kill processes, install drivers, reset adapters, open handles on game/anti-cheat processes, or change game priority/affinity.
- Calibration: `scripts/user/adaptive-rtt.ps1`, `adaptive-load.ps1`, `adaptive-calibrate.ps1`, `adaptive-tuning-ab.ps1`; gate writes only via `scripts/admin/calibrate-tuning.ps1`. Live/admin/anti-cheat runs require approval and an entry in `docs/BUILD_REPORTS/PENDING_APPROVALS.md`; results go in `docs/BUILD_REPORTS/ADAPTIVE_CALIBRATION.md`.

## User-Mode Network Path Engine (opt-in)

- Lives in `crates/network-path/` (`radial-network-path`) plus launcher wiring in `crates/launcher-ui/src/network_path_{commands,routes,store}.rs`, `ui/modules/network-path-panel.js`, and the dedicated **Network** tab. Design and measured report: `docs/NETWORK_PATH_ENGINE_DESIGN.md`, `docs/NETWORK_PATH_ENGINE_REPORT.md`.
- User-mode only: no WinDivert, Wintun, TAP, Npcap/pcap, WFP, drivers, injection, hooking, detours, or anti-cheat modification; no packet interception or transparent game-capture claim. Relay binds only `127.0.0.1`/`::1`; non-loopback custom peer activation returns `RemoteModeDisabled`; FEC is disabled.
- Route ownership is limited to individual `/32`/`/128` host routes. Preview is read-only; apply requires the exact unexpired confirmation token plus elevation and fsyncs the journal (`network_path_routes.json`) before `CreateIpForwardEntry2`. Restore is explicit and only deletes an exact table match with `Protocol == MIB_IPPROTO_NETMGMT && Origin == NlroManual`; `RouteNotFound` clears the absent record, other errors retain it. Never touch default routes, DNS, firewall, adapters, game priority/affinity, or game launch records.
- Guard and Network Path stay independent; share no policy, journal, or process handles. `network_path_engine` is opt-in and default `false`; it gates profile/secret writes, route apply, and simulator start, while status/diagnostics/adapters/simulator stop and route restore stay ungated so recovery always works.
- SOCKS5 credentials live only in `network_path_secrets.json` as current-user DPAPI `dpapi:v1:` values; `network_path.json` holds only `secret_ref` and never secrets. Launcher commands (13) must stay in exact sync across `main.rs`, `command_manifest.rs`, `capabilities/default.json`, and `ui/hero_adapter.js`.
- Elevated route mutation and live relay/game/anti-cheat runs require separate approval (record in `docs/BUILD_REPORTS/PENDING_APPROVALS.md`); benchmarks are `cargo run -p radial-network-path --release --example benchmarks` and must stay loopback-only/read-only.

## Rules for Modifications

1. **Behavioral Invariance**: Never alter game launch behavior or user data formats.
2. **Contract Preservation**: Keep hero messages (`updateHero`, `stopVideo`) and `%APPDATA%\RadialLauncher\` file schemas intact.
3. **Layer Separation**: Never add Windows API references to `radial-core`, and never expose UI types from `radial-media`.
4. **Secrets Privacy**: Never log, hardcode, or commit API keys. Use untracked `crates/media/src/Secrets.rs`, env vars, or DPAPI user settings (see `docs/SECRETS.md`).
5. **Continuous Verification**: Run `cargo test -p <crate> --release` for the affected crate after every modification, and `cargo test --workspace --release` before committing cross-crate changes.
6. **File Size Limit**: Keep all Rust and non-vendored JS source files under `crates/` below 300 lines (`powershell -ExecutionPolicy Bypass -File .\tools\check-line-limits.ps1`).
7. **Guard Safety Invariants**: Deny list overrides any catalog or user setting; `journal.json` is written with `fsync` before any OS mutation; rollback is LIFO; IPC clients never pass PIDs, paths, or commands; `guard-service` never opens handles to game processes; fail closed on unreadable `profiles.json` or insecure `%ProgramData%\RadialGuard` ACLs.
8. **Network Path Safety Invariants**: Loopback-only relay; `network_path_routes.json` fsynced before `CreateIpForwardEntry2`; host-route-only exact-match ownership with explicit restore; no interception/system mutations/game-launch changes; DPAPI-only Network Path secrets; exact 13-command ACL sync.
9. **Feature Flags**: New opt-in features go in `features.json` behind `FeaturesConfig` with conservative defaults; nine core flags (`use_tauri_launcher`, `accent_per_game`, `playtime_lastplayed`, `pin_collections`, `hotkey_search`, `tray_single_instance`, `welcome_first_run`, `xinput`, `guard_controls`) are **locked on** per owner direction 2026-12-14 — forced `true` on load/save in `FeaturesConfig`, hidden from Settings, and the agent no longer consults `features.json` for `use_tauri_launcher`. The remaining five (`images_per_slice`, `themes_json`, `cinematic_mode`, `settings_export_import`, `network_path_engine`) stay opt-in. Interactive Guard mutations (start/restore/protect/profile) stay backend-gated on `guard_controls`; Stop (`Off`/rollback) is never gated. Network Path mutations stay gated on `network_path_engine`; simulator stop and owned-route restore are never gated.
