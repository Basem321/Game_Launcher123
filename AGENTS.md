# Agent Guide: Radial Launcher

Fortnite-style radial game launcher in .NET 8 (WPF code-only + WebView2). Designed for low-token AI comprehension.

## Essential Commands
- Build: `dotnet build -c Release` (must always have 0 errors, 0 new warnings)
- Test: `dotnet test -c Release` (260+ tests must all pass)
- Single-File Publish: `powershell -ExecutionPolicy Bypass -File .\build.ps1`
- Rust build: `cargo build --workspace --release`
- Rust test: `cargo test --workspace --release`

## Mascot diagnostics
- Automated UI/WebView2 checks must use `--mascot-hidden-test --mascot-offscreen-probe`; this places the window outside the virtual desktop and sets `WS_EX_NOACTIVATE`.
- `--mascot-stage-probe` runs cancellation and one-scene checks; `--mascot-stress-probe` runs 20 scenes. Both require `--mascot-hidden-test --mascot-offscreen-probe`.
- `--mascot-ui-probe` routes synthetic wheel, keyboard, and button events and checks empty/single-item guards, resize/DPI setup, Escape, and close during a scene.
- `--mascot-debug` enables diagnostics; `--mascot-capture` saves temporary canvas snapshots. `--mascot-spike-disable-webgl` uses a temporary WebView2 profile to exercise renderer failure.
- Never use the visible `--mascot-spike` mode for automated tests while collaborating with the user.

## Directory Structure
- `src/Core/`: Pure contracts (`Abstractions/`), models (`Models/`), cleaning (`Naming/`), and math (`Wheel/`). Zero WPF/Registry.
- `src/Discovery/`: Scans local launchers (`Providers/`) and resolves duplicates. Only depends on Core.
- `src/Media/`: Resolves artwork and metadata via ordered `IMediaSource` pipeline (`Sources/`), cache, and failure tracking.
- `src/Infrastructure/`: Storage (`JsonFileStore`), settings (`AppSettings`), audio (`SoundService`), and native Windows APIs.
- `src/App/`: `CompositionRoot`, `Program.cs`, WPF code-only views (`Views/`), and theming (`Theming/`).
- `assets/`: Static web resources (`web/hero.html`), sound effects (`sounds/`), and app icon (`app.ico`).
- `docs/`: Architecture guides (`ARCHITECTURE.md`), codemap (`CODEMAP.md`), refactor plan, and screenshots.
- `tests/`: Mirrors `src/` (`Core/`, `Discovery/`, `Media/`, `Infrastructure/`) + architecture reflection guard tests.
- `crates/core/`: Rust contracts, models, naming, parsing, wheel math, and Guard policy/journal logic.
- `crates/discovery/` and `crates/media/`: Rust game providers and media pipeline.
- `crates/guard-service/`, `crates/guard-agent/`, `crates/guard-cli/`: Optional Rust Game Guard service, user-session agent, and CLI.
- `crates/launcher-ui/`: Rust/Tauri launcher UI; disabled by default unless explicitly enabled in feature settings.

## Adaptive Bandwidth Guard (v3)

- Lives entirely in `crates/guard-service/src/adaptive/` plus `engine/adaptive_engine.rs` and `engine/adaptive_actuate.rs`; `radial-core` stays Windows-free.
- Signals: gateway/internet/game RTT (1 s sampling, median of last 5) and per-process ETW 3 s/10 s tx/rx plus UDPv6. Identity is `start_time` + image path; unverifiable means untouched.
- Active audio PIDs and the foreground window come from `guard-agent` via `Request::SessionContext` (`crates/ipc/src/session_context.rs`, `guard-agent/src/session_report.rs`), because a session-0 service cannot read them. The service accepts a report only from the installed `guard-agent.exe` in the active console session (session from the pipe, never the payload), keeps it fresh for 5 s, and uses it as exclusion inputs only. A fresh report replaces the session-0 probe instead of merging with it.
- `ProtectedList` deny list always wins. VPN/tunnel owners, active audio sessions (including the in-session agent report), foreground owner, services, other sessions, security tools, and browsers (except a proven `network.mojom.NetworkService`) are excluded. The launcher gets TCP-only throttle only; it is never suspended. The game is never opened, suspended, throttled, or re-prioritized.
- Every mutation is journaled before apply and rolled back LIFO. Tuning (DSCP 46/8, `TcpAckFrequency=1`, `CPMINCORES=100` on AC) stays disabled until `%ProgramData%\RadialGuard\tuning_gate.json` proves ≥3 randomized A/B runs and ≥10% p95 improvement.
- Never kill processes, install drivers, reset adapters, open handles on game/anti-cheat processes, or change game priority/affinity.
- Calibration: `scripts/user/adaptive-rtt.ps1`, `adaptive-load.ps1`, `adaptive-calibrate.ps1`, `adaptive-tuning-ab.ps1`; gate writes only via `scripts/admin/calibrate-tuning.ps1`. Live/admin/anti-cheat runs require approval and an entry in `docs/BUILD_REPORTS/PENDING_APPROVALS.md`; results go in `docs/BUILD_REPORTS/ADAPTIVE_CALIBRATION.md`.

## Rules for Modifications

1. **Behavioral Invariance**: Never alter game launch behavior, asset loading paths, or user data formats.
2. **Contract Preservation**: Keep WebView2 messages (`updateHero`, `stopVideo`) and `%APPDATA%\RadialLauncher\` file schemas intact.
3. **Layer Separation**: Never add WPF/Registry references to `Core/`, and never expose WPF controls from `Media/`.
4. **Secrets Privacy**: Never log, hardcode, or commit API keys. Use untracked `Secrets.cs`.
5. **Continuous Verification**: Run `dotnet test -c Release` after every single modification before committing.
6. For Rust changes, also run the affected crate's `cargo test -p <crate> --release`; run `cargo test --workspace --release` for cross-crate or protocol changes.
7. **File Size Limit**: Keep all Rust and non-vendored JS source files under `crates/` below 300 lines (`powershell -ExecutionPolicy Bypass -File .\tools\check-line-limits.ps1`).
8. **Guard Safety Invariants**: Deny list overrides any catalog or user setting; `journal.json` is written with `fsync` before any OS mutation; rollback is LIFO; IPC clients never pass PIDs, paths, or commands; `guard-service` never opens handles to game processes; fail closed on unreadable `profiles.json` or insecure `%ProgramData%\RadialGuard` ACLs.
