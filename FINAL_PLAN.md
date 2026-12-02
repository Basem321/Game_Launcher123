# Radial Launcher + Game Guard — Final Completion Plan

> **Canonical Reference**: This document is the single authoritative plan for completing **Radial Launcher + Game Guard** from the current repository baseline (`build/all-phases` @ `c24c480`, `2026-12-02`). It supersedes all prior plans (`RADIAL_GUARD_MASTER_PLAN.md`, `docs/refactor-plan.md`, `docs/RadialLauncher_Deep_Scan_Bugs.md`, `docs/FINAL-REPORT.md`).
>
> **Core Goal**: One unified personal launcher + Game Guard system where permanent background processes (`guard-service` + `guard-agent`) consume **< 15 MB combined Private Working Set** during gameplay, the UI exits cleanly on game launch to free 100% of UI memory, and measurable ping stability improves without ever touching game or anti-cheat processes.

---

## 1. Current Baseline Audit (Verified Read-Only on `2026-12-02`)

### 1.1 Repository & Toolchain State
- **Branch / HEAD**: `build/all-phases` at `c24c480` (`docs(build): record P5h partial closure`), `0` remotes configured, empty `git stash`.
- **Toolchain**: `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)` (in `%USERPROFILE%\.cargo\bin`), `.NET SDK 10.0.115` targeting `net8.0-windows10.0.17763.0`.
- **Live Service & ETW (on dev machine)**:
  - `RadialGuard` Windows Service (`LocalSystem`, `AUTO_START (DELAYED)`, `C:\Program Files\RadialGuard\guard-service.exe`) is `RUNNING` (from earlier M3 install).
  - `RadialGuardETW` trace session is currently `Running` (pre-P2 binary lacks demand gating until user runs elevated reinstall in `F`).
  - `%ProgramData%\RadialGuard` contains `config.json` (133 B) and `guard-service.log` (3,548 B); `journal.json`, `catalog.json`, `profiles.json` are absent.
- **`%APPDATA%\RadialLauncher` vs `P0_APPDATA_SHA256.csv` (749 baseline rows)**:
  - Current file count: `750` (`0` missing, `1` added `logs\discovery_2026-12-02.log`, `6` changed: `logs\sound.log`, `overrides.json`, `logs\media_lookup.log`, `Cache\cache.json`, `cache_failures.json`, `steam_resolution_cache.json`, all previously noted in P0/P5_1/P5h).
- **Pre-existing Unstaged WIP (C0.2 — keep untouched until C4/P7b)**:
  - Modified: `assets/web/mascot/mascot.html`, `src/Infrastructure/Audio/SoundService.cs`, `tests/RadialLauncher.Tests/Core/SpinSequenceTests.cs`, `tests/RadialLauncher.Tests/Infrastructure/SoundServiceTests.cs`
  - Untracked: `Robot_sounds/` (14 `.wav` files), `docs/screenshots/mascot-spike-*.png` (4 PNGs), `files.zip`

### 1.2 What Is Done
| Area | Status | Verified Components & Evidence |
|---|---|---|
| **C# Launcher (`src/`)** | **Built / Verified at P0** | WPF + WebView2 radial wheel, 10 discovery providers, media pipeline (`Steam > Proxy > IGDB > SGDB > Wikipedia > Local`), identity gate, DPAPI secrets, `GuardPipeClient` (`GameGuardEnabled=false`), 3D Three.js Mascot (`assets/web/mascot/*`), `AccentColorExtractor`, `PinnedStore`, `AutoCollectionBuilder`, `PlaytimeFormatter`, `LaunchHistoryStore`. P0 baseline: **217/217 passed**. |
| **Rust Core (`crates/core`)** | **Built (1 fixture fail)** | Models, `Guard` catalog/profiles/policy/protected list/journal, naming (`NameCleaner`, `NameNormalizer`, `NameCandidateGenerator`, `TitleSanity`, `GameIdentityGate`), `VdfParser`, `WheelGeometry`, `SpinPlanner`, `GameSorter`, `SpinSequence`, `CharacterDefinition`. |
| **Rust Discovery (`crates/discovery`)** | **Built / Live Parity Matched** | All 10 providers (`Steam`, `Epic`, `GOG`, `Xbox`, `EA`, `Ubisoft`, `BattleNet`, `Registry`, `FolderScan`, `Manual`), dedup priority, `IShellLinkW::GetPath` (no `Resolve()`), `discovery-snapshot`. P5h device comparison: **13/13 matched**, `P5_compare.json = []`. |
| **Rust IPC & Guard (`crates/ipc`, `guard-service`, `guard-cli`, `guard-agent`)** | **Built (P3b ETW gating & P2 live check pending)** | Framed 4-byte LE JSON over `\\.\pipe\RadialGuard`, `RadialGuardAgent`, `RadialGuardEvents`; SDDL DACLs + image-path validation; SCM (`DelayedAutostart` preserved), DO Registry (`DoSvc` policy-only, `DOMaxUploadBandwidth` removed), `NtSuspendProcess`/`NtResumeProcess` (`start_time` verified), NetQoS `ActiveStore`; atomic `fsync` + `MoveFileExW` journal + crash recovery; demand-gated network ETW/ICMP + bufferbloat analysis; `Kernel-Process` ETW + `events_pipe` + event-driven agent detector + Win32 tray + `Ctrl+Alt+R` hotkey. |

### 1.3 What Is Remaining (Not Done)
1. **C0**: Formal baseline report (`docs/BUILD_REPORTS/C0.md`) + `docs/BUILD_REPORTS/appdata_manifest_C0.csv` + `BLOCKED-SECRETS` recording.
2. **C1 (Close P5)**: Sandbox overrides (`RADIAL_LAUNCHER_DATA_DIR`, `RADIAL_GUARD_DATA_DIR`), eliminating `%TEMP%` writes from all tests, fixing `name_candidates` fixture parity, splitting `policy.rs` (< 300 lines), and re-running full Rust (`>= 41`, 0 failed) and .NET (`>= 217`, 0 failed) suites cleanly in sandbox.
3. **C2 (P3b)**: Gating `RadialGuardKernelProcess` on connected agent subscriber AND Guard enabled with 5-second stop delay (never starting at bare service startup), fixing `library.json` v2 parsing in `guard-agent`, fake-clock tests, and `scripts/user/mem-sample.ps1`.
4. **C3 (P6 — `crates/media`)**: Porting the full media pipeline to Rust (`Steam > Media Proxy > IGDB > SteamGridDB > Wikipedia > Local fallback`), gitignored `Secrets.rs` + `Secrets.example.rs`, C#/Rust cache round-trips (`cache.json`, `cache_failures.json`, `overrides.json`, `steam_resolution_cache.json`, logs), TTLs, IGDB 4 req/s + backoff, and offline mocked fixture tests.
5. **C4 (P7a Design Gate -> P7b Tauri `crates/launcher-ui`)**:
   - **P7a**: Extract real colors from C# code into `assets/web/theme.css`, build standalone `assets/web/preview.html`, **HARD STOP** for user visual review.
   - **P7b**: Build `crates/launcher-ui` on Tauri 2 behind `UseTauriLauncher=false` (in `features.json`), reuse `hero.html` via thin JS adapter, transparent click-through mascot overlay, mascot polish verification, `rodio` audio (easter egg default off), `NullMascotStage` spin guarantee, `GameStarted` graceful close + 3s process-specific kill fallback, accessibility (`>= 4.5:1`, `>= 40px` targets, keyboard + XInput), and explicit adoption commit for the C0.2 Mascot/Sound WIP.
6. **C5 (P8 — Feature Flags)**: `features.json` at `%APPDATA%\RadialLauncher\features.json` (all keys default `false`). Batch 1 (`accent_per_game`, `playtime_lastplayed` via new `play_stats.json` from detection events without polling, `pin_collections`, `images_per_slice`) + Batch 2 (`hotkey_search`, `tray_single_instance`, `welcome_first_run`, `xinput`, `themes_json`, `cinematic_mode`, `settings_export_import`) + mascot flags (`poke`, `jetpack`, `steam_vapor`). Auto-update remains `NOT DONE`.
7. **C6 (P9 — Installer & Verification Scripts, write-only)**: Hardened `installer/install.ps1` and `uninstall.ps1` (refuse uninstall while `journal.json` is open), `scripts/elevated/verify-all.ps1` (never run by agent), `scripts/user/ping-ab.ps1`, `scripts/user/game-session.ps1`, `scripts/user/mem-sample.ps1`, PowerShell parse validation, and `docs/BUILD_REPORTS/LIVE_CHECKLIST.md`.
8. **F (Final Verification)**: Clean Release builds, `clippy -D warnings`, `cargo fmt --check`, full sandbox test suites, static/file-size/security/privacy checks, unchanged real AppData manifest check, and `docs/BUILD_REPORTS/FINAL.md`.

### 1.4 Verified Bugs & Issues Currently in Repo
1. **BUG-1 (Critical — `crates/guard-agent/src/library.rs:62-65, 140`)**: `KnownGames::from_library_json` parses `Vec<DetectedGameEntry>` directly, whereas C# `GameDiscoveryService.SaveCache` writes v2 `{ "schema": 2, "generatedAt": "...", "games": [...] }`. On real `library.json`, `KnownGames` silently returns empty (`0` games), breaking the `+3` discovered-game detection score. Line 140 also uses a real game title in a unit test.
2. **BUG-2 (Current Failure — `tests/fixtures/name_candidates.json`)**: Fails both C# `NameCandidateFixture_MatchesCSharp` (5/6) and Rust `reads_candidate_cases_from_csharp_fixture` (55/56) because expectations in `name_candidates.json` were hand-written in `7ef5dbf` without matching `NameCandidateGenerator.cs`, and use real game titles.
3. **BUG-3 (P3b Defect — `crates/guard-service/src/main.rs:80` & `guard-agent/src/detector/events.rs`)**: `guard-service` unconditionally starts `RadialGuardKernelProcess` at service startup, and `guard-agent` subscribes unconditionally without reading `GameGuardEnabled`.
4. **BUG-4 (Sandbox & `%TEMP%` Writes)**: `AppPaths` (C#) and `GuardPaths`/`KnownGames`/`discovery` providers (Rust) lack `RADIAL_LAUNCHER_DATA_DIR` / `RADIAL_GUARD_DATA_DIR` overrides. Several tests write to `%TEMP%` (`RealDiscoveryReportTests.cs`, `SteamProviderManifestTests.cs`, `AccentColorStoreTests.cs`, `JsonConfigTests.cs`, `crates/guard-service/src/paths.rs:109`, `recovery.rs`, `tests.rs`, `crates/discovery/src/providers/folder_scan.rs:174`).
5. **BUG-5 (`BLOCKED-SECRETS` — `src/Infrastructure/Settings/Secrets.cs:5-7`)**: Gitignored `Secrets.cs` contains non-empty key literals (`DefaultIgdbClientId`, `DefaultIgdbClientSecret`, `DefaultSteamGridDbApiKey` = `<redacted>`). Git history (`d03ff55`) contains only empty strings in `Secrets.example.cs` and symbol references in `AppSettings.cs`.
6. **BUG-6 (File Size & HEAD Test Mismatch)**: `crates/core/src/guard/policy.rs` is `316` lines (> 300-line rule). In HEAD, `SpinSequenceTests.cs:145` asserts `referencePosition.x == -1.0` while committed `character.json:74` has `1.0` (corrected only in unstaged C0.2 WIP).
7. **BUG-7 (`installer/uninstall.ps1:17-42`)**: Ignores `guard-cli off` errors and does not refuse uninstall while `journal.json` remains open.
8. **BUG-8 (D15 Storage Split Gap)**: User-level Guard settings (`guard.json`: profile, manual protected/throttle lists) are read by `guard-agent`, while `guard-service` reads/mutates `%ProgramData%\RadialGuard\profiles.json` and C# Settings only toggles `GameGuardEnabled` in `settings.json`.
9. **Confirmed Resolved**: All 26 bugs from the old Nov 9 `RadialLauncher_Deep_Scan_Bugs.md` report are already fixed in `src/`.

---

## 2. Hard Boundaries & Proven Empirical Rules

### 2.1 Fixed Boundaries (Violation Stops Current Step)
1. **Repo-only writes**: Temporary data goes only under `artifacts/` (gitignored). Never write to `%TEMP%`, `%LOCALAPPDATA%`, or outside the repo.
2. **Data isolation**: Never write to real `%APPDATA%\RadialLauncher` or `%ProgramData%\RadialGuard`. Tests/tools use `RADIAL_LAUNCHER_DATA_DIR` and `RADIAL_GUARD_DATA_DIR`. Read-only hash checks are allowed.
3. **Zero Admin Execution**: Never execute elevated commands. Write scripts to `scripts/elevated/<name>.ps1` with purpose, exact commands, changes made, and rollback steps, and register them in `docs/BUILD_REPORTS/PENDING_APPROVALS.md` for user execution.
4. **Process & Anti-Cheat Safety**: Never launch a game, open a handle (`OpenProcess`) to a game or anti-cheat process, inject, hook, or load a kernel driver. Never touch VALORANT unless explicit chat approval is given after Phase F.
5. **Secrets Privacy**: Never print, read, copy, or commit API key values. Redacted checks output `file:line` with literals replaced by `<redacted>`. `Secrets.cs` and `Secrets.rs` stay gitignored; `*.example.*` hold empty `""`.
6. **Sanitized Identifiers**: No personal names, usernames, full profile paths (`C:\Users\...`), AppIDs, or real game titles in code, fixtures, committed files, or reports. Fixtures use neutral names (`"Game One"`, etc.); live discovery output uses counts and reason codes only.
7. **Safe Git Hygiene**: No `git add -A`, `git stash`, `git reset --hard`, `git checkout -- <file>`, `git clean`, history rewrite, or push. Stage only by explicit path. Keep C0.2 WIP unstaged until C4/P7b.
8. **Schema Invariance**: Existing `%APPDATA%\RadialLauncher` schemas (`library.json`, `settings.json`, `overrides.json`, `cache_failures.json`, `Cache\cache.json`, `steam_resolution_cache.json`, `pins.json`, `launch_history.json`, `accent_cache.json`, `keys.json`) never change. New settings go in new files (`features.json`, `guard.json`, `play_stats.json`).
9. **Size & Simplicity**: New files stay **< 300 lines**. Legacy C# exceptions (`RadialWindow.cs`, `WheelView.cs`, `Config.cs`, `GameDiscoveryService.cs`, `SettingsDialog.cs`, `WheelConfigLoader.cs`, `IgdbMediaService.cs`, `SteamIdResolver.cs`, `FixMatchDialog.cs`, `MediaResolver.cs`, `SoundService.cs`, `SteamGridDbService.cs`) must not grow. No DI containers, no MVVM toolkits, no `tokio` in `guard-service`, no heavy frameworks. `guard-agent` and UI run non-admin.
10. **Default-Off & Reference Invariance**: Existing C# behavior is the reference. Every new feature/flag defaults to `false` (`GameGuardEnabled=false`, `UseTauriLauncher=false`, all keys in `features.json = false`).
11. **Evidence Discipline**: Every phase writes `docs/BUILD_REPORTS/<ID>.md` distinguishing `BUILT`, `AUTO-TESTED`, `LIVE-TESTED` (user file + SHA256), `LIVE-PENDING`, `ASSUMED`, `NOT DONE`, `BLOCKED`.

### 2.2 Locked Decisions (`D1`–`D18` + Grilling Resolutions `Q1`–`Q7`)
- **D1 / Q4 (ETW Gating)**: `guard-service` owns `RadialGuardKernelProcess` ETW; starts ONLY when `>= 1` agent subscriber is connected AND Guard is enabled; stops within `5s` of last disconnect/disable. `guard-agent` reads `GameGuardEnabled` from `settings.json` (respecting `RADIAL_LAUNCHER_DATA_DIR`), subscribes only when enabled, and falls back to launcher `GameStarted` + manual list if ETW fails. Zero polling.
- **D2 / D3**: `assets/data/battlenet_products.json` holds BNet product map; `FolderScan` excludes `RadialLauncher*` prefix (done).
- **D4 / D5 / Q6 / Q7 (Flags & Schema Safety)**: Keep `settings.json` schema strictly untouched (matching `tests/fixtures/models.json`). Store `UseTauriLauncher=false` and all Batch 1/2/Mascot flags (`false` default) in `%APPDATA%\RadialLauncher\features.json`. Keep C# `AppSettings` untouched so existing C# behavior/tests remain reference-invariant.
- **D6 / D18 / Q1 (Secrets)**: Record `BLOCKED-SECRETS` in `C0` (`Secrets.cs:5-7`), leave `Secrets.cs` untouched for user key rotation, use empty gitignored `crates/media/src/Secrets.rs` + `Secrets.example.rs` in `C3`, and keep `C1–F` offline via fixtures/mocks.
- **D7**: Network telemetry (`RadialGuardETW` + ICMP ping) runs only during an active Guard session or within a 60s `GetMetrics` lease.
- **D8**: Detector score `>= 4` (`+3` discovered, `+3` anti-cheat, `+2` fullscreen D3D, `+1` graphics DLL, `+5` manual exe); debounce `8s` start / `30s` stop.
- **D9**: Dynamic per-game accent color used only when WCAG contrast `>= 4.5:1`; otherwise fallback `#A855F7`.
- **D10**: Auto-update is `NOT DONE`.
- **D11 / D12 / D13 / D14**: Offline fixture media tests; stdout JSON in-memory comparison; Rust `IShellLinkW::GetPath` only (no `Resolve()`); targeted tests per phase, full suites at `C1` and `F`.
- **D15**: Service config (`config.json`, `catalog.json`, `profiles.json`) in `%ProgramData%\RadialGuard` (SYSTEM/Admin writable); user Guard prefs (`guard.json`) in `%APPDATA%\RadialLauncher` (agent read-only).
- **D16**: `RADIAL_LAUNCHER_DATA_DIR` and `RADIAL_GUARD_DATA_DIR` sandbox env overrides across all C# and Rust path providers.
- **D17**: Git history remains untouched (`0` remotes, no rewrite).
- **Q2 (Plan Consolidation)**: `FINAL_PLAN.md` at repo root is the single plan; `RADIAL_GUARD_MASTER_PLAN.md`, `docs/refactor-plan.md`, `docs/RadialLauncher_Deep_Scan_Bugs.md`, and `docs/FINAL-REPORT.md` are removed. `ARCHITECTURE.md`, `CODEMAP.md`, `GUARD_DESIGN.md`, `NOTICE.md`, `PROXY.md`, `MASCOT-*.md`, `SPIKE_REPORTS/`, and `BUILD_REPORTS/` are preserved.
- **Q3 (`C1.3` Naming Fixture)**: Keep C# `NameCandidateGenerator.cs` behavior as reference, replace real game names in `tests/fixtures/name_candidates.json` with neutral titles, regenerate expected arrays with `RADIAL_REGEN_FIXTURES=1`, verify Rust parity, and add a regression test.
- **Q5 (C0.2 Mascot/Sound WIP)**: Stay unstaged/untouched during `C0–C3`; explicitly review and adopt `mascot.html`, `SoundService.cs`, `SpinSequenceTests.cs`, `SoundServiceTests.cs`, and `Robot_sounds/*.wav` as a dedicated commit in `C4/P7b` (leaving `files.zip` and spike PNGs untracked or archived under `artifacts/`).

### 2.3 Empirical Hardware/OS Findings (Authoritative over Assumptions)
- **QoS**: Registry GPO fails on Windows 11 Home; **NetQoS `ActiveStore` via WMI** works immediately for outbound throttling without `gpupdate` and leaves no persistent state across reboot.
- **`DoSvc`**: SCM config/start denied (`Access is denied`) even as `LocalSystem` -> policy-only via registry (`DODownloadMode`), omitted from service catalog.
- **`DOMaxUploadBandwidth`**: Deprecated and `0` means unlimited -> removed from catalog/actuators.
- **`BITS` / `UsoSvc` / `wuauserv`**: SCM disable + stop + restore works when `DelayedAutostart` is preserved.
- **ETW Network**: Requires Admin/SYSTEM; clean stale session on start; real PID comes from payload `"PID"` (header PID is `4`).
- **Process Events**: Standard-user `Win32_ProcessStartTrace` fails (`0x80131501`), so service owns `Kernel-Process` ETW and forwards events over `RadialGuardEvents`.

---

## 3. Execution Order & Gates

```mermaid
flowchart LR
    C0["C0: Read-Only Baseline"] --> C1["C1: Close P5 (Sandbox + Fixtures + Tests)"]
    C1 --> C2["C2: P3b (ETW Gating + library.json v2 Fix)"]
    C2 --> C3["C3: P6 (crates/media in Rust)"]
    C3 --> P7a["C4 / P7a: Theme CSS + preview.html"]
    P7a --> STOP1{{"HARD STOP: Visual Review"}}
    STOP1 --> P7b["C4 / P7b: Tauri 2 launcher-ui + Mascot + rodio"]
    P7b --> C5["C5: P8 (features.json Batch 1 & 2)"]
    C5 --> C6["C6: P9 (Installer + Verification Scripts)"]
    C6 --> F["F: Full Build, Clippy, Fmt, Tests, Static Gates, FINAL.md"]
    F --> STOP2{{"HARD STOP: User Runs LIVE_CHECKLIST.md"}}
```

Every code modification phase ends with:
- `dotnet build -c Release` -> `0` warnings, `0` errors
- `cargo build --workspace --release` -> `0` warnings, `0` errors
- Explicit path-by-path `git add` + `git commit` + `docs/BUILD_REPORTS/<ID>.md`

---

## 4. Phase-by-Phase Execution Plan

### Phase C0 — Read-Only Baseline
- **Writes allowed**: ONLY `docs/BUILD_REPORTS/C0.md` and `docs/BUILD_REPORTS/appdata_manifest_C0.csv`.
- **Tasks**:
  1. Record git state (`git status --short --branch`, `git log --oneline -15`, `git stash list`, `git remote -v` count/visibility).
  2. Classify C0.2 pre-existing WIP (plus document `FINAL_PLAN.md` and the 4 removed obsolete docs) without staging/reverting C0.2 files.
  3. Record toolchain versions (`rustc`, `cargo`, `dotnet --version`, `TargetFramework`).
  4. Hash every file under `%APPDATA%\RadialLauncher` to `docs/BUILD_REPORTS/appdata_manifest_C0.csv` (hashes/relative paths only); compare with `P0_APPDATA_SHA256.csv` and `P5_1` accepted changes.
  5. Record `%ProgramData%\RadialGuard` filenames/sizes and `sc.exe query/qc RadialGuard` + `logman query -ets` (read-only).
  6. Run redacted working-tree and git-history secret checks: log `BLOCKED-SECRETS` for `src/Infrastructure/Settings/Secrets.cs:5-7` (`<redacted>`), confirm `git check-ignore` on `artifacts/`, `Secrets.cs`, `Secrets.rs`, and note Q1 decision to rotate externally while continuing offline.
- **Exit Gate**: Commit `docs/BUILD_REPORTS/C0.md` and `docs/BUILD_REPORTS/appdata_manifest_C0.csv` by explicit path.

---

### Phase C1 — Close P5 (Sandbox, Static Write Audit, Fixtures, Full Suites)
- **Tasks**:
  1. **Sandbox Env Overrides (D16)**:
     - C#: Update `AppPaths` (`src/Infrastructure/Storage/AppPaths.cs`) and any direct `Environment.GetFolderPath(ApplicationData)` consumers (`PinnedStore`, `LaunchHistoryStore`, `AccentColorStore`, `SoundService`, `WebViewEnvironmentProvider`, `ManualProvider`, `BattleNetProvider`, etc.) so `RADIAL_LAUNCHER_DATA_DIR` overrides `AppDataDir` when set (unset = unchanged default).
     - Rust: Update `GuardPaths::from_program_data()` (`crates/guard-service/src/paths.rs`) to honor `RADIAL_GUARD_DATA_DIR`, and `KnownGames::load_default()` / `user_prefs_path()` (`crates/guard-agent/src/library.rs`) + `discovery` providers (`battlenet.rs`, `manual.rs`, `epic.rs`) to honor `RADIAL_LAUNCHER_DATA_DIR` / `RADIAL_GUARD_DATA_DIR`.
     - Add unit tests verifying default path unchanged when unset, and override used when set. Commit.
  2. **Static Write Audit & `%TEMP%` Remediation**:
     - Refactor tests writing to `Path.GetTempPath()` / `std::env::temp_dir()` (`RealDiscoveryReportTests.cs`, `SteamProviderManifestTests.cs`, `AccentColorStoreTests.cs`, `JsonConfigTests.cs`, `crates/guard-service/src/paths.rs`, `recovery.rs`, `engine/tests.rs`, `crates/discovery/src/providers/folder_scan.rs`) to write inside `artifacts/test-data/<run-id>/` and clean up after run.
     - Split `crates/core/src/guard/policy.rs` (316 lines) into `< 300`-line modules.
     - Grep `src`, `crates`, `tests` to confirm zero unguarded writes to real AppData/ProgramData/%TEMP%.
  3. **Fix Naming Fixture Parity (C1.3 / Q3)**:
     - Keep C# `NameCandidateGenerator.cs` behavior intact.
     - Replace real game titles in `tests/fixtures/name_candidates.json` with neutral strings (`"Game One (Seamless Co-op)"`, `"Game Two: Seamless Mod"`), regenerate expected arrays using `RADIAL_WRITE_P5_FIXTURES=1 RADIAL_REGEN_FIXTURES=1`, verify `candidate.rs` produces identical output, and add a regression test preventing parenthetical-window drift.
  4. **Full Sandbox Verification**:
     - Run `cargo test --workspace --release` with `RADIAL_LAUNCHER_DATA_DIR` & `RADIAL_GUARD_DATA_DIR` in `artifacts/test-data/<run-id>`: require `>= 41` passed (expect `~77+`), `0` failed.
     - Run `dotnet test -c Release` in the same sandbox: require `>= 217` passed, `0` failed.
     - Run unflagged `P5FixtureParity` filter: require `6/6` passed.
     - Re-run C0.4 AppData manifest hash comparison: **must match C0.4 with 0 differences**.
- **Exit Gate**: Write & commit `docs/BUILD_REPORTS/C1.md` closing P5 `COMPLETE`.

---

### Phase C2 — P3b (ETW Gating & `guard-agent` Library v2 Fix)
- **Tasks**:
  1. **Fix `library.json` v2 Bug (`crates/guard-agent/src/library.rs`)**:
     - Support both v2 `{ "schema": 2, "games": [...] }` and v1 `[...]` formats in `KnownGames::from_library_json`.
     - Replace real game title in unit test (`line 140`) with neutral `"Game One"` and add v2 schema regression tests.
  2. **Demand-Gated `RadialGuardKernelProcess` ETW (D1 / Q4)**:
     - Update `crates/ipc/src/events.rs` & `crates/guard-service/src/events_pipe.rs` / `event_hub.rs` / `kernel_process/session.rs` so `KernelProcessSession` is managed by a lifecycle controller (parallel to `TelemetryDemand`):
       - **Start** `RadialGuardKernelProcess` ONLY when `subscriber_count >= 1 && guard_enabled == true` (cleaning up any stale `RadialGuardKernelProcess` session at start).
       - **Stop** within `<= 5 seconds` after `subscriber_count == 0` OR `guard_enabled == false`.
       - Service startup alone NEVER creates `RadialGuardKernelProcess`.
     - Update `crates/guard-agent` (`library.rs` + `detector/events.rs` + `detector/runner.rs`):
       - Read `GameGuardEnabled` from `%APPDATA%\RadialLauncher\settings.json` (using `RADIAL_LAUNCHER_DATA_DIR`).
       - Maintain the `RadialGuardEvents` subscription ONLY while Guard is enabled (disconnect promptly when disabled; reconnect when enabled).
     - Keep `RadialGuardETW` (Kernel-Network) + ICMP strictly demand-gated per D7.
  3. **Fake-Clock Tests & Verification**:
     - Pure state-machine tests with fake monotonic clock covering: service startup idle (`off`), subscribe with guard disabled (`off`), subscribe with guard enabled (`on`), enable->disable transition, last-subscriber disconnect + `<= 5s` grace stop, reconnect before 5s cancels stop.
     - Grep proof that `crates/guard-service/src/main.rs` contains zero startup-time `KernelProcessSession::start` calls.
  4. **Memory Sampling Script**:
     - Create `scripts/user/mem-sample.ps1` measuring Private Working Set + Working Set by process name (`guard-service`, `guard-agent`, `launcher-ui`, `RadialLauncher`). Mark live measurement `LIVE-PENDING`.
- **Exit Gate**: Build + tests green, commit, write & commit `docs/BUILD_REPORTS/C2.md`.

---

### Phase C3 — P6 (`crates/media`: Rust Media Pipeline)
- **Tasks**:
  1. **Create `crates/media`** (all files `< 300` lines, added to workspace `Cargo.toml`, using `ureq` blocking HTTP, no `tokio`):
     - `src/Secrets.example.rs` (tracked, empty `""` fields) + `src/Secrets.rs` (gitignored via `*Secrets.rs`, empty defaults). Verify `git check-ignore -v crates/media/src/Secrets.rs`.
     - Ordered pipeline matching C# `MediaResolver`: **Steam (no key) -> Media Proxy (optional) -> IGDB -> SteamGridDB -> Wikipedia -> Local fallback**. Missing keys skip cleanly with diagnostic log reason (`media_lookup.log` schema/format preserved).
     - `SteamIdResolver` + `TitleSanity` + `NameCandidateGenerator` integration (via `radial-core`).
     - Required test assertions: `"TLauncher (Minecraft)"` / parenthetical extracts `"Minecraft"`; `"Yharnam Together"` resolves `"Bloodborne"` candidate; `TitleSanity` rejects version-hex and GUID titles.
     - IGDB rate limiter (`<= 4 req/s`, token caching bound to `client_id`, `429` exponential backoff) and HTTP status classification (`401`/`403` invalid key, `429` rate limit, network error).
  2. **Cache Parity & Round-Trip Tests**:
     - Implement exact C# schemas for `Cache/cache.json` (plus 20 MB per-file download cap, 30-day TTL), `cache_failures.json` (7d `NotFound`, 24h `Network`/`RateLimited`, 30d `NotAGame`), `overrides.json`, `steam_resolution_cache.json`, and `logs/media_lookup.log` under `RADIAL_LAUNCHER_DATA_DIR`.
     - Clear caches cleanly on credential change, `Rescan`, or `Fix Match`.
     - **Bidirectional round-trip tests** (using neutral fixtures): file written by C# deserializes identically in Rust, and file written by Rust deserializes identically in C#.
     - **Fake-clock TTL tests** and **100% mocked HTTP transport tests** (zero live network in automated tests).
- **Exit Gate**: Build + clippy + tests green (if any parity item cannot be verified offline, mark `PARTIAL` and list exact missing parts), commit, write & commit `docs/BUILD_REPORTS/C3.md`.

---

### Phase C4 — P7a (Visual Design Gate) -> P7b (Tauri 2 `launcher-ui` + Mascot + Audio)

#### Part P7a — Design Extraction & Standalone Preview (**HARD STOP**)
1. Audit actual colors/brushes across `src/App/Views/WheelView.cs` (`ApplyTheme`, scrims, hub, strokes), `RadialWindow.cs`, `SettingsDialog.cs`, `FixMatchDialog.cs`, `hero.html` (remember `UITheme.cs` holds geometry/metrics only).
2. Generate `assets/web/theme.css` containing extracted tokens (comparing against Master Plan 7.5.0 notes as reference only, never overriding real extracted values without reason).
3. Build standalone `assets/web/preview.html` (opens directly in any browser without Tauri) showcasing:
   - 8-slice Radial Wheel + hub + page dots + hint bar + Surprise Me + close button
   - Top-right Guard status pill
   - Guard Settings tab
   - Guard Dry-run confirmation dialog
   - Telemetry & Bufferbloat screen (SVG/canvas ping chart + per-process table + suggestions)
4. **HARD STOP**: Commit P7a (`docs/BUILD_REPORTS/C4_P7a.md`), ask Basem to compare `preview.html` visually with the running C# app and provide any color/layout corrections (`LIVE-PENDING`). Do not begin P7b until approved.

#### Part P7b — Tauri 2 `crates/launcher-ui` + Mascot + Audio (After Visual Approval)
1. **Tauri 2 Shell (`crates/launcher-ui`, `< 300` lines/file)**:
   - Gated behind `UseTauriLauncher=false` in `features.json` (read by `guard-agent` tray/hotkey launcher command).
   - Static HTML/CSS/JS frontend (no React/Vue/bundler), bundling `assets/web/hero.html`, `hls.min.js`, `theme.css`, and `assets/web/mascot/*` locally (zero CDN).
   - Thin JS adapter preserving exact `hero.html` message contract (`window.updateHero(...)`, `window.stopVideo()`, `{type:"fullscreen", value:bool}`).
   - Direct integration with `crates/core`, `crates/discovery`, `crates/media`, and `guard-agent` pipe (`\\.\pipe\RadialGuardAgent`) — NEVER talks directly to `guard-service`.
2. **Transparent Click-Through Mascot Window & Polish Verification**:
   - Verify installed Tauri v2 crate API for transparent + click-through (`ignore_cursor_events` / window config) from official crate docs (`ASSUMED` if any behavior requires live GPU check).
   - Verify all mascot polish items across `assets/web/mascot/*.js` & split any oversized files `< 300` lines:
     - Crossfade `0.15–0.25 s`, `wait` state loops `Idle`/`Sitting`, distance-coupled walk speed with whole stride cycles + easing, exponential yaw smoothing, `character.json` timeline (`timeScale` clamped `0.8–1.25`), impact hit-stop & recoil, step timing from timeline, integer frame pacing `n = round(refreshHz / 60)`, zero `toDataURL` in draw loop (only debug capture), semantic sound events mapped via `sounds.json`, anger sequence `<= 4 s`.
   - Spin **must never wait**: if mascot is disabled or not ready, immediately run `NullMascotStage` (add automated test).
3. **In-Process Audio (`rodio`)**:
   - Play UI hover/click and mascot semantic WAV events via `rodio` in `launcher-ui` Rust process (mapped through `sounds.json`). `mascot_easter_egg_voice` defaults `false`.
4. **Lifecycle & Accessibility**:
   - On `GameStarted`, `guard-agent` requests graceful close of `launcher-ui`; after `3 seconds` timeout, kills **only its own** spawned `launcher-ui` PID (never unrelated processes).
   - Contrast `>= 4.5:1`, clickable targets `>= 40 px`, keyboard + XInput navigation with visible `--accent` focus ring.
5. **C0.2 Mascot/Sound WIP Decision (Q5)**:
   - Review `git diff` of C0.2 WIP (`mascot.html`, `SoundService.cs`, `SpinSequenceTests.cs`, `SoundServiceTests.cs`, `Robot_sounds/*.wav`). Adopt in a **separate commit by explicit path**, recording before/after SHA256 hashes (keep `files.zip` and spike PNGs untracked/outside commits).
- **Exit Gate**: Write & commit `docs/BUILD_REPORTS/C4.md`.

---

### Phase C5 — P8 (Feature Flags via `features.json`)
- **Schema**: New file `%APPDATA%\RadialLauncher\features.json` (respecting `RADIAL_LAUNCHER_DATA_DIR`), **every boolean key defaults to `false`** (`UseTauriLauncher` + all Batch 1/2/Mascot keys). Keep C# `settings.json` untouched (`Q6`/`Q7`).
- **Batch 1**:
  1. `accent_per_game`: Extract accent color; verify contrast `>= 4.5:1`, else `#A855F7` (D9).
  2. `playtime_lastplayed`: New `%APPDATA%\RadialLauncher\play_stats.json`, accumulating playtime minutes strictly from Guard/launcher detection events (`GameStarted` -> `GameStopped`), **zero process polling**.
  3. `pin_collections`: Pinning (`pins.json`) + `AutoCollectionBuilder` collections.
  4. `images_per_slice`: Per-slice background artwork rendering.
- **Batch 2**:
  5. `hotkey_search`: Global/in-UI quick search filter.
  6. `tray_single_instance`: Named Mutex (`Local\...`) single-instance UI guard, non-admin.
  7. `welcome_first_run`: First-run onboarding overlay.
  8. `xinput`: Controller navigation via `windows` XInput bindings.
  9. `themes_json`: Custom `theme.json` override loading into `theme.css` CSS variables.
  10. `cinematic_mode`: Reduced chrome / fullscreen trailer mode.
  11. `settings_export_import`: User-picked JSON file export/import (excluding plaintext secrets or safely preserving schema).
- **Mascot Extras**: `mascot_poke`, `mascot_jetpack`, `mascot_steam_vapor` behind flags defaulting `false`.
- **Auto-update**: Explicitly marked `NOT DONE` (D10).
- **Testing**: At least 1 automated test per feature + explicit "flag=false equals baseline behavior" parity tests.
- **Exit Gate**: Commit per batch, write & commit `docs/BUILD_REPORTS/C5.md`.

---

### Phase C6 — P9 (Installer & Verification Scripts — Write-Only)
- **Rules**: Write and parse-check with PowerShell AST parser ONLY. **Never execute elevated scripts.**
- **Deliverables**:
  1. `installer/install.ps1`: Harden `%ProgramData%\RadialGuard` ACLs (`SYSTEM`/`Administrators` Full, `Users` ReadOnly), configure `delayed-auto` + failure restart actions (`2s/2s/5s`), record interactive user SID + `install_dir` in `config.json`, support deploying `launcher-ui.exe` alongside `guard-service.exe` / `guard-cli.exe` / `guard-agent.exe`.
  2. `installer/uninstall.ps1`: Attempt `guard-cli off` cleanly; **refuse uninstall and exit non-zero** if `%ProgramData%\RadialGuard\journal.json` still exists/is open after rollback attempt.
  3. `scripts/elevated/verify-all.ps1`: Automated admin verification harness covering install, service status, `kill -9` crash recovery + snapshot compare, `Kernel-Process` ETW probe, and 2-minute telemetry idle check (`P2-LIVE-01`), saving transcript to `docs/BUILD_REPORTS/live/`. Add/update entry in `PENDING_APPROVALS.md`.
  4. `scripts/user/ping-ab.ps1`: 1 sample/second raw CSV logger computing `n`, `min`, `mean`, `median`, `P95`, `max`, `stdev`, `loss` across alternating `OFF/ON` rounds.
  5. `scripts/user/game-session.ps1`: Read-only user session logger (Guard status, memory via `mem-sample.ps1`, non-anti-cheat game validation).
  6. `docs/BUILD_REPORTS/LIVE_CHECKLIST.md`: Step-by-step live run guide for Basem.
- **Validation**: Parse-check every `.ps1` file with `[System.Management.Automation.Language.Parser]::ParseFile(...)`.
- **Exit Gate**: Commit by explicit path, write & commit `docs/BUILD_REPORTS/C6.md`.

---

### Phase F — Final Verification & Master Report
1. **F1 Build & Lint Gate (0 warnings, 0 errors)**:
   - `dotnet build -c Release`
   - `cargo build --workspace --release`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo fmt --check`
2. **F2 Automated Test Gate (Sandbox Only)**:
   - With `RADIAL_LAUNCHER_DATA_DIR` and `RADIAL_GUARD_DATA_DIR` set under `artifacts/test-data/<run-id>`:
   - `dotnet test -c Release` (`>= 217` passed, `0` failed, `P5FixtureParity` 6/6)
   - `cargo test --workspace --release` (`>= C1` passed, `0` failed)
   - Verify coverage across: fixture parity, detector scorer + 8s/30s debounce, journal rollback triggers, IPC framing, C#/Rust cache round-trips, theme extraction, `NullMascotStage` spin fallback, and `features.json` flags.
3. **F3 Static & Boundary Audit (Zero Hits Required)**:
   - All `src/` & `crates/` files `< 300` lines except documented legacy C# exceptions.
   - Zero hits in committed/source files for: personal profile paths (`C:\Users\...`), usernames, real game titles/AppIDs in tests/fixtures, hardcoded key literals (redacted check; `Secrets.cs` remains `BLOCKED-SECRETS` reminder until user rotates keys), `OpenProcess` on non-service PIDs, `Win32_ProcessStartTrace`, and process-listing polling timers in Guard paths.
   - `git check-ignore -v` passes for `artifacts/`, `Secrets.cs`, `Secrets.rs`.
   - Real `%APPDATA%\RadialLauncher` SHA256 manifest matches `appdata_manifest_C0.csv` exactly.
4. **F4 Live Checklist Hand-off**:
   - Provide `docs/BUILD_REPORTS/LIVE_CHECKLIST.md` covering: (1) Admin run of `scripts/elevated/verify-all.ps1` -> `docs/BUILD_REPORTS/live/`, (2) `ping-ab.ps1` 3 rounds `OFF/ON/OFF/ON/OFF/ON` (`>= 100` samples/state), (3) optional non-anti-cheat `game-session.ps1`, (4) `UseTauriLauncher=true` visual comparison vs `preview.html`, (5) `VALORANT: NOT RUN` (requires separate explicit user approval after `F`).
5. **F5 Final Report (`docs/BUILD_REPORTS/FINAL.md`)**:
   - Complete matrix of every master-plan feature classified strictly as `BUILT` / `AUTO-TESTED` / `LIVE-PENDING` / `ASSUMED` / `NOT DONE` / `BLOCKED` (nothing marked `LIVE-TESTED` without a user-supplied file in `docs/BUILD_REPORTS/live/` + SHA256).
   - **HARD STOP**: Present final summary & checklist to user.
