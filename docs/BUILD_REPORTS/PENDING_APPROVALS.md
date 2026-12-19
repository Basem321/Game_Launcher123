# Pending Approvals

> `docs/BUILD_REPORTS/live/` is gitignored; live evidence files stay local.
> Tracked evidence is under `docs/BUILD_REPORTS/adaptive/` and the reports in this directory.
> The 2026-12-09 elevated run is summarized in `LIVE_VERIFICATION_20261209.md`.

## P2-LIVE-01 — Two-minute idle telemetry measurement

- **Objective:** Verify that the newly built `RadialGuard` service records zero `TELEMETRY ICMP_PROBE` entries during 120 seconds with Guard inactive and no metrics requests.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\p2-verify-idle-telemetry.ps1`
- **Reason elevated execution is required:** The check temporarily replaces the installed service executable and stops/starts the Windows service.
- **Changes made during the check:** The installed service binary is backed up, replaced with the Release build, and the service is restarted for the measurement. An evidence file is written under `docs/BUILD_REPORTS/live/`.
- **Rollback:** The script restores the backed-up service executable, restores the service's original Running/Stopped state, and removes its temporary backup in `finally`.
- **Status:** **PASS on the current Release build (2026-12-09).** `0` ICMP probe
  lines over 120 s with Guard inactive; evidence
  `docs/BUILD_REPORTS/live/P2_idle_telemetry_20261209-100923.txt`. The installed
  `guard-service.exe` SHA-256 was `A8905853...0DDF`, matching `target\release`.
  The earlier 2026-12-02 PASS remains on file as
  `live/P2_idle_telemetry_20261202-151034.txt`.

## P9-LIVE-01 — Full elevated service, ETW demand-start, and uninstall-lock verification

- **Objective:** Verify `installer/install.ps1` deployment, confirm `RadialGuardKernelProcess` ETW session is stopped when idle, and confirm `installer/uninstall.ps1` refuses uninstall if `journal.json` is locked.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-all.ps1`
- **Reason elevated execution is required:** Installs/restarts the Windows service under `%ProgramFiles%\RadialGuard` and `%ProgramData%\RadialGuard` and queries kernel ETW sessions via `logman.exe`.
- **Changes made during the check:** Installs/restarts `RadialGuard` and writes verification output to `docs/BUILD_REPORTS/live/verify-all.txt`.
- **Rollback:** Run `powershell -ExecutionPolicy Bypass -File .\installer\uninstall.ps1` (or re-run `.\installer\install.ps1`).
- **Status:** **PASS on the current Release build (2026-12-09).** `verify-all.txt`
  records `Service Status: Running`, `RadialGuardKernelProcess running while idle:
  False`, and `Uninstall while journal locked: refused (Refusing uninstall: rollback
  journal remains ...)`. Because no real journal existed, the script created a valid
  synthetic empty journal for the lock test, held it with `FileShare.None`, and removed
  it afterwards; a pre-existing journal is never deleted. The refused uninstall stopped
  `guard-agent`; the script restarted it (`guard-agent running after check: True`).
  Post-run state: service Running, agent running, `journal.json` absent.
- **Combined runner:** `scripts/elevated/verify-pending.ps1` runs this check,
  P2-LIVE-01, and N-01 in one elevated session, writes
  `docs/BUILD_REPORTS/live/verify-pending-<stamp>.txt`, and writes the stable marker
  `live/verify-pending-latest.txt` for callers that must not wait on the elevated
  process tree.

## N-01 — HKLM Registry Key Create/Rollback Live Check (Admin)

- **Objective:** Verify creating a missing HKLM key under `HKLM\SOFTWARE\RadialGuardTest\N01Probe`, writing `REG_DWORD`, keeping non-empty keys, and deleting empty keys on rollback.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-registry-key-create.ps1`
- **Reason elevated execution is required:** Writes and deletes a temporary test key under `HKLM\SOFTWARE\RadialGuardTest`.
- **Changes made during the check:** Creates `HKLM\SOFTWARE\RadialGuardTest\N01Probe` temporarily and writes `docs/BUILD_REPORTS/live/verify-registry-key-create.txt`.
- **Rollback:** The `finally` block removes `HKLM\SOFTWARE\RadialGuardTest` recursively.
- **Status:** **PASS on the current Release build (2026-12-09).** Verified HKLM key
  creation, DWORD write, preservation of a non-empty key, deletion of the empty key,
  and recursive rollback of `HKLM\SOFTWARE\RadialGuardTest`; the probe key is absent
  after the run. Evidence: `docs/BUILD_REPORTS/live/verify-registry-key-create.txt`.
  Unit tests still cover the same APIs under `HKCU\Software\RadialGuardUnitTest_*`.

## N-08 — Library-only Guard Activation Threshold (Product Decision)

- **Question:** Should a discovered `library.json` executable alone (`+4`) activate Game Guard, or should activation require at least two signals (`library` = `+3`, default threshold = `4`)?
- **Options:**
  1. Require two signals by default (`in_discovered_library = +3`, `activation_threshold = 4`, configurable in `guard.json`).
  2. Allow single-signal activation (`activation_threshold = 3` in `guard.json`).
- **Safe default implemented:** `in_discovered_library` is `+3` and `activation_threshold` defaults to `4` (configurable in `guard.json`).
- **Status:** **Approved by owner (safe default kept) — 2026-12-09.**

## N-09 — Graphics DLL Inspection Without Game Handle (Product/Security Decision)

- **Question:** `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE)` inspects modules of candidate processes, which can touch anti-cheat-protected games. Should this signal remain disabled by default?
- **Options:**
  1. Keep `check_graphics_dll = false` by default in `guard.json` (zero module snapshots on candidate processes unless explicitly opted in).
  2. Enable `check_graphics_dll = true` or replace with an ETW ImageLoad-based check in `guard-service`.
- **Safe default implemented:** `check_graphics_dll` defaults to `false` in `guard.json`; Toolhelp module snapshots are skipped unless enabled.
- **Status:** **Approved by owner (safe default kept) — 2026-12-09.**

## N-10 — `AddUserProtected` / `AddUserThrottle` in Launcher UI (Product/Security Decision)

- **Question:** Should `AddUserProtected` and `AddUserThrottle` be exposed in `launcher-ui` (with filename-only validation and entry cap), or remain `guard-cli` only?
- **Options:**
  1. Keep `AddUserProtected`/`AddUserThrottle` restricted to `guard-cli` (and `manual_exes` in `guard.json`).
  2. Expose filename-only UI controls with an entry limit and allow them through `agent_pipe_server.rs`.
- **Safe default implemented:** CLI-only (`agent_pipe_server.rs` continues to block `AddUserProtected`/`AddUserThrottle` from the UI).
- **Status:** **Approved by owner (safe default kept) — 2026-12-09.**

## N-04 — Auto-Update Design Approval (Product/Security Decision)

- **Question:** Approve the signing, channel, and rollback design in `docs/AUTO_UPDATE_DESIGN.md` before implementing any network binary download/execution.
- **Safe default implemented:** Not implemented (`NOT DONE` per D10); design documented in `docs/AUTO_UPDATE_DESIGN.md`.
- **Status:** **Approved by owner (safe default kept) — 2026-12-09.** Auto-update remains design-only.

## M-03 — NetQoS Outbound Throttle A/B Measurement (Live User Check)

- **Objective:** Measure real ping/P95 jitter impact of NetQoS `ActiveStore` outbound throttling (`A`: Guard Off vs `B`: Guard On).
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\user\throttle-ab.ps1`
- **Status:** Not executed; script added at `scripts/user/throttle-ab.ps1`.

## P9-LIVE-02 — User A/B ping and memory sample (non-admin)

- **Objective:** Record ICMP latency and the Guard service/agent Private Working Set
  without admin rights, and confirm the `< 15 MB` combined Private Working Set target.
- **Commands:**
  - `powershell -ExecutionPolicy Bypass -File .\scripts\user\ping-ab.ps1 -Label baseline`
  - `powershell -ExecutionPolicy Bypass -File .\scripts\user\mem-sample.ps1 -Samples 5 -IntervalSeconds 2`
- **Status:** **Idle portion executed 2026-12-09.** `guard-service` 0.92 MB +
  `guard-agent` 1.28 MB = **2.20 MB** combined Private Working Set (target `< 15 MB`),
  total Working Set 17.05 MB; ping 30 samples, mean 74.8 ms, P95 78 ms, 0% loss.
  The ping value is a baseline snapshot; an earlier run on the same connection showed
  a transient 129.4 ms mean.
- **Pending:** Guard ON/OFF ping A/B during a real non-anti-cheat game, and memory
  during gameplay. Evidence: `docs/BUILD_REPORTS/live/P9-LIVE-02-idle-20261209.json`.

## P-05 — Service Hardening Proposal (`sc sidtype` / `sc privs`, Optional Admin Action)

- **Proposal (not executed):**
  - `sc.exe sidtype RadialGuard unrestricted`
  - `sc.exe privs RadialGuard SeImpersonatePrivilege/SeChangeNotifyPrivilege/SeDebugPrivilege/SeLoadDriverPrivilege`
- **Impact Analysis:**
  - `NtSuspendProcess` on user-session processes as `LocalSystem` works without `SeDebugPrivilege` unless PPL/protected; keep `SeDebugPrivilege` only if needed for non-admin user processes, or omit if only normal user apps are suspended.
  - `NetQoS` WMI (`ROOT\StandardCimv2`) and `Kernel-Process` / `Kernel-Network` ETW sessions require `LocalSystem` (or `Performance Log Users` for ETW). `sidtype unrestricted` is compatible with WMI and ETW; `sidtype restricted` can break WMI/SCM/ETW access unless explicit service-SID ACLs are added.
- **Status:** Proposal only; not executed.

## N-15 — UI Logo / Icon Trademark Review (Owner Decision)

- **Question:** Verify whether the custom icon/logo assets used in the UI resemble any third-party trademark before public distribution.
- **Safe default implemented:** Left unchanged; flagged for owner review.
- **Status:** **Approved by owner (safe default kept) — 2026-12-09.**

## N-17 — Collections Wheel UX (Owner Decision)

- **Question:** In the Rust Tauri UI, Collections are cycled/shown via wheel collections vs direct game slices on the main wheel in C#. Should the current Rust UX be kept or changed?
- **Safe default implemented:** Kept current Rust UX unchanged.
- **Status:** **Approved by owner (safe default kept) — 2026-12-09.**

## Adaptive Bandwidth Guard — Live Checks and Owner Decisions

### A-LIVE-01 — RTT / load calibration (user session, external traffic)

- **Objective:** Measure gateway/internet/game RTT and load response for the
  adaptive baseline, controller, and response-time constants.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-calibrate.ps1 -Targets 1.1.1.1 -GameHost <game-server-ip> -DurationSeconds 60 -Loads none,upload,download,both`
- **Privileges:** standard user; no service install. The script sends HTTP load
  to the URL passed in `-UrlBase` (default `https://speed.cloudflare.com`) for
  the stated duration. Confirm the data allowance before running.
- **Changes made:** none to the system; writes JSON under
  `docs/BUILD_REPORTS/adaptive/`.
- **Status:** **Executed 2026-12-07** with synthetic HTTP load only. No game
  host was available, so gateway and internet RTT were measured. Results are in
  [`ADAPTIVE_CALIBRATION.md`](ADAPTIVE_CALIBRATION.md).

### A-LIVE-02 — Tuning A/B and gate write (admin, changes system settings)

- **Objective:** Prove whether DSCP 46/8, `TcpAckFrequency=1`, and/or
  `CPMINCORES=100` improve p95/p99 RTT before enabling them.
- **Exact commands (one candidate at a time):**
  - `powershell -ExecutionPolicy Bypass -File .\scripts\admin\live-ab.ps1 -Candidates tcp_ack -Rounds 5 -DurationSeconds 60 -ResetGate`
  - `powershell -ExecutionPolicy Bypass -File .\scripts\admin\calibrate-tuning.ps1 -ReportPath <report.json> -Apply`
- **Reason elevated execution is required:** `%ProgramData%\RadialGuard` is
  ACL-protected; the A/B enable/disable commands may write NetQoS policies,
  `TcpAckFrequency`, or the active power scheme.
- **Changes made:** `scripts/admin/live-ab.ps1` toggles one candidate at a time
  through `scripts/admin/set-candidate.ps1`, which records the original value
  and restores it on Disable. Only `scripts/admin/calibrate-tuning.ps1` writes
  `tuning_gate.json`, after validating ≥3 randomized rounds and ≥10% improvement
  on every target. It backs up an existing gate to `tuning_gate.json.bak`.
- **Rollback:** delete `%ProgramData%\RadialGuard\tuning_gate.json` and restore
  `tuning_gate.json.bak` if it existed; restore the candidate's original
  registry/power values with the owner's disable command.
- **Status:** **Executed 2026-12-07.** `tcp_ack` passed the 3 × 30 s screen at
  +11.11% worst-target but failed the 5 × 60 s confirmation at −188.99%.
  `dscp_offender` (−38.18%) and `dscp_game` (−147.22%) regressed.
  `core_parking` was invalid because `CPMINCORES` was already 100. The gate is
  absent and every candidate is restored. Results are in
  [`ADAPTIVE_CALIBRATION.md`](ADAPTIVE_CALIBRATION.md).

### A-LIVE-03 — Full rollback after session end and simulated crash (admin)

- **Objective:** Verify QoS, registry, and power values return 100% to their
  originals and `journal.json` is empty after a normal stop, a failed apply,
  and a simulated service crash.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\admin\live-rollback.ps1`
  after installing the release build.
- **Reason elevated execution is required:** installs/replaces the service and
  writes under `%ProgramData%\RadialGuard`.
- **Changes made:** the harness adds a temporary `curl.exe` throttle and a
  registry/power fixture, then restores all of them; `profiles.json` is written
  BOM-free so the service parses it.
- **Status:** **Executed 2026-12-07** on installed build SHA-256
  `9167CB182E99A6DDD4DDAC78551348EBAFDC871C234AF23B0442C9EE0C3DD5C8`.
  **18/18 checks passed** for normal session, simulated crash, and simulated
  power-scheme change; no journal, QoS policy, registry fixture, or test process
  remained. Evidence: `docs/BUILD_REPORTS/live/rollback-20261207-110809.json`.

### A-LIVE-04 — Test on a kernel anti-cheat game (owner approval only)

- **Objective:** Optional compatibility check with Vanguard/EAC/BattlEye.
- **Status:** **Blocked by default.** Do not run any adaptive or Guard test on
  these games without explicit owner approval and a disposable test account.

### A-LIVE-05 - Safe scenario batch (owner approved 2026-12-07)

- **Objective:** Exercise the remaining safe scenarios without any game:
  guilty download, VPN/tunnel owner, active voice call, and external congestion.
- **Commands:** `scripts/user/adaptive-scenarios.ps1 -Scenario <download|vpn|audio|nooffender|comms>`
  and `scripts/admin/live-qos-observe.ps1` (elevated, ActiveStore + adapter probe).
- **Status:** **Executed 2026-12-07.** Download, VPN process, VPN adapter,
  voice-app safety net, and external congestion all passed. The active voice
  call **failed**: the process holding an Active Core Audio session was
  throttled and suspended because `audio_pids()` cannot see the user session
  from session 0. Mitigated by making voice/call apps throttle-only; the full
  fix was not implemented at the time. **Update 2026-12-08:** the in-session
  audio/foreground probe is implemented, unit/wire-tested, and passed the live
  re-run in `A-LIVE-06`.
- **Evidence:** `docs/BUILD_REPORTS/adaptive/scenario-*.json`,
  `qos-observe-20261207-131750.json`, `tunnel-adapter-20261207-133442.json`.

### A-LIVE-06 - In-session audio and foreground re-run (executed 2026-12-08)

- **Objective:** On the installed build, verify that `guard-agent` reports the
  active audio PID and the foreground PID to the service, and that neither
  process receives a throttle or suspension. This is the live verification of
  defect 2's fix.
- **Commands:**
  - `powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-scenarios.ps1 -Scenario audio -DurationSeconds 90`
  - `powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-scenarios.ps1 -Scenario foreground -DurationSeconds 90`
- **Reason approval is required:** The check must run on the installed Release
  build (install/replace via `installer/install.ps1`, UAC), with `guard-agent`
  running in the user session; each scenario starts a live Guard session on the
  user's desktop. Synthetic HTTP load only; no game, anti-cheat process, or
  protected app is started.
- **Changes made during the check:** Back up and replace the installed
  binaries, restart the service and agent; each scenario starts a Guard session,
  applies the normal adaptive path, then calls `guard-cli off`. Evidence is
  written under `docs/BUILD_REPORTS/adaptive/`.
- **Rollback:** `guard-cli off`, restore the backed-up binaries, restart the
  service. Both test processes must remain untouched, so no QoS policy or
  journal entry should remain.
- **Status:** **Executed 2026-12-08; passed.** Both 90 s runs used the installed
  Release build (service and agent hashes matched `target/release`) and synthetic
  HTTP load only; no game, anti-cheat, or protected app was started.
  - `audio`: **8/8 checks**, loader PID 1328 (`audio-load.exe`), 32
    `SESSION CONTEXT` lines, peak 350 ms vs 67 ms baseline, zero loader
    decisions, exit 0. Session `20261208131200-5344-9`.
  - `foreground`: **9/9 checks**, loader PID 15716 (`fg-load.exe`), 28
    `SESSION CONTEXT` lines, window match `1050408`, peak 504 ms vs 67 ms
    baseline, zero loader decisions, exit 0. Session `20261208133251-5344-12`.
  - Every adaptive action in both runs named `chrome.exe`; no `RG_*` QoS policy
    or journal remained after `guard-cli off`.
  - Evidence: `docs/BUILD_REPORTS/adaptive/scenario-audio-20261208-151158.json`
    and `scenario-foreground-20261208-153247.json`; numerical details in
    `ADAPTIVE_CALIBRATION.md`.
- **Fix found during the check:** `guard-cli` talks to the service pipe
  directly and never creates a session, so the agent did not know a session was
  active. `guard-agent` now probes `Request::Status` (idle 2 s, active 1 s) and
  reports the active session through the normal state machine. Covered by
  `only_a_status_response_carries_the_session_state`.
- **Harness fix found during the check:** the evidence reader keeps only
  plain-string `SESSION CONTEXT` lines (newest 120) and a 64 KB journal prefix,
  so a damaged log cannot inflate the JSON or PowerShell memory again. The
  foreground loader readiness wait polls `fg-ready.txt` for up to 15 s, and
  decisions include their `at` timestamp for correlation with the last report.

### A-OWNER-01 — Adaptive decisions (safe defaults recorded, confirmation pending)

| Question | Safe default implemented |
|---|---|
| Suspend a browser's network process | Allowed only with `--utility-sub-type=network.mojom.NetworkService` proof; the browser as a whole is never suspended |
| Kill a process | **No**; no code path calls `TerminateProcess` |
| Enable DSCP / `TcpAckFrequency` / Core Parking | Disabled until a calibration report passes the gate |
| Disable EEE / power-saving on the NIC | **No**; would require a one-time installer action with owner approval |
| First-suspension notification | Enabled in the Guard panel |
| External ping target | `1.1.1.1`, configurable in service config |
| `adaptive_memory.json` | Enabled, capped at 200 entries |

- **Status:** **Approved by owner (safe default kept) — 2026-12-09.**

## Pipe Squatting Live Check (Non-Admin)

- **Objective:** Verify on a live installed service that a non-admin user cannot create an additional instance of `\\.\pipe\RadialGuard`, `\\.\pipe\RadialGuardEvents`, or `\\.\pipe\RadialGuardAgent` (`0x00120183` SDDL blocks `FILE_CREATE_PIPE_INSTANCE`).
- **Status:** **Executed 2026-12-09 from a non-elevated (medium-integrity) session.**
  All three pipes refused a second instance with `UnauthorizedAccessException`.
  Evidence: `docs/BUILD_REPORTS/live/pipe-squat-20261209-093754.json`.
- **Command:** `powershell -ExecutionPolicy Bypass -File .\scripts\user\verify-pipe-squat.ps1`
- **Automated coverage:** `sddl_grants_explicit_rw_without_append_or_dac_and_blocks_extra_user_instances` in `crates/ipc/tests/pipe_server_test.rs`.

## GC-01 — Interactive Guard Controls in the Launcher UI (Owner Decision)

- **Question:** May the launcher app itself start/stop the Guard at any time (Start/Stop buttons in the Guard panel), instead of the panel staying read-only behind `guard_controls=false`?
- **Decision:** **Approved by owner — 2026-12-14.** The owner asked to control the Guard from the app itself.
- **Implemented:**
  - `guard_controls` defaults to `true` for fresh/missing `features.json` keys (explicit saved `false` still respected; tick "Interactive Guard controls" in Settings once to enable on existing installs).
  - The Settings checkbox is functional: the BUG-091 `preserve_privileged_flags` sanitizer is removed for this flag; it round-trips like every other feature (`guard_controls_round_trips_both_ways_through_settings_store`).
  - Guard panel gains a **Start Guard** button beside Stop (overview tab, interactive mode): the exe hint is the selected game's exe basename or a synthetic `manual-panel.exe`, mirroring the agent tray toggle; the agent still enforces the configured profile and the service fail-closed checks apply.
  - Backend gating: `guard_start`, `guard_restore_offender`, `guard_protect_app`, and `set_guard_profile` require `guard_controls`; `guard_stop` (Off/rollback) is deliberately never gated so protection can always be stopped from the app.
- **Unchanged:** N-10 still stands — `AddUserProtected`/`AddUserThrottle` remain CLI-only and blocked at the agent pipe; nothing here exposes them in the UI.

## GC-02 — Core Feature Flags Locked On (Owner Direction)

- **Direction:** **Owner — 2026-12-14 (supersedes GC-01's explicit-false wording).** The nine currently-true core flags must not be user-alterable at all; only the remaining opt-in flags stay in Settings.
- **Locked `true` (forced on load and save by `FeaturesConfig::lock_core_flags`, toggles removed from the Settings UI):** `use_tauri_launcher`, `accent_per_game`, `playtime_lastplayed`, `pin_collections`, `hotkey_search`, `tray_single_instance`, `welcome_first_run`, `xinput`, `guard_controls`. A hand-edited `features.json` cannot disable them (load forces `true`).
- **Agent side:** `guard-agent` no longer consults `features.json` for `use_tauri_launcher` (`is_tauri_launcher_enabled()` is unconditionally `true`; the tray still falls through to other targets if `launcher-ui.exe` is absent beside the agent).
- **Still user-settable (Settings checkboxes remain):** `images_per_slice`, `themes_json`, `cinematic_mode`, `settings_export_import`.

## LP-01 — Lower the Ping! Auto-Run and Interactive UX Verification (Pending Approval)

- **Objective:** Verify on a real interactive Windows desktop session (WebView2, installed Release build) that the prominent `Lower the Ping!` switch shows honest simulation/diagnostics copy, persists `LowerPingEnabled`/`lowerPingEnabled` across restarts through the transactional `set_lower_ping_enabled` command (rolling back and verifying `LowerPingEnabled` on second-write failure, and showing degraded state when rollback/recovery fails), toggles `network_path_engine` only on explicit ON, stops the simulator ungated on OFF without changing routes/Guard, and that the collapsed-by-default **Advanced** dialog opens/closes with Escape/focus trap and keeps recovery controls usable. Also verify after a real game launch (`ShellExecuteW` success) that the detached helper sends `Request::GameStarted` **only when `game_guard_enabled` is on** (never because `lower_ping_enabled` is on), independently auto-starts only the deterministic loopback simulation (`seed 1`, `SingleBest`) when `lower_ping_enabled && network_path_engine`, logs non-secret failures without blocking/failing launch, and leaves routes/profiles/secrets/adapters/system unchanged; confirm no game-exit hook (simulation remains until toggled off/stopped/relaunch). Use a safe controlled test executable, not a commercial/anti-cheat game.
- **How to run (manual/approval):** install the staged Release build via `dist\Setup.exe` in an isolated VM, launch a disposable non-anti-cheat test program registered as a game, toggle the switch/Advanced, relaunch, and inspect `%APPDATA%\RadialLauncher\settings.json` (`LowerPingEnabled`) and `features.json` (`network_path_engine`), simulator status/diagnostics, logs, and Guard status/journal. No elevated route mutation, live relay/SOCKS5/network traffic, or anti-cheat game is included in this check.
- **Rollback:** set the switch OFF, stop simulation/restore routes/stop Guard from Advanced if any were explicitly started, then uninstall with `installer/uninstall.ps1` / Windows uninstall. No OS route, firewall, DNS, adapter, or service-configuration mutation is performed by the auto-run helper itself.
- **Status:** **Not executed** (requires interactive desktop session and owner approval). Automated verification performed on the Windows host: 535 workspace release Rust tests (truth-table/independence helpers, transaction fault-injection/rollback/file-restart/legacy/corrupt tests, deterministic in-process thread tests, and genuine separate-OS-process tests A–I for the cross-process transaction lock: ON/OFF races, unrelated feature/settings updates, fault-injected rollback isolation, 3-process updates, process termination/`WAIT_ABANDONED`, partial-ON degraded recovery, bounded timeout, separate data directories, equivalent path aliases, and restart/recovery; the cross-process suite ran 5 consecutive times plus the full workspace run with 0 failures), 16 JS test files / 110 tests (mock-DOM switch behavior, failure/degraded reconciliation, changed-field merge contracts, cross-process lock source contracts, static ACL/UI contracts), line limits, `git diff --check`, and CODEMAP regeneration. `cargo audit`, `cargo deny`, and `build.ps1` (`dist/Setup.exe`) were last run in the preceding stabilization pass and not rerun in the concurrency or cross-process passes (no dependency changes). Neither audit performed interactive WebView2 smoke or the controlled post-launch test: the host reported only 0.84–0.94 GB free of 7.32 GB RAM with six existing `msedgewebview2` processes, and `shell_cli.rs` has no safe headless launch-test flag (`--generate` rewrites `library.json`; `--help`/`--version` show a message box). Static/automated and separate-process tests are not an interactive UI result. No live WebView2 interaction, real game launch, or live ping/latency improvement is claimed.

## NP-APPROVAL-01 — Elevated Owned Host-Route Apply/Restore (Pending Approval)

- **Objective:** Verify on an isolated elevated Windows VM that `network_path_route_preview` → `network_path_route_apply` refuses without an exact unexpired token/elevation, writes `network_path_routes.json` with `fsync` before `CreateIpForwardEntry2`, and explicit `network_path_route_restore` deletes only exact-match `MIB_IPPROTO_NETMGMT && NlroManual` owned `/32`/`/128` rows while leaving unrelated/default routes untouched.
- **Exact command:** manual elevated Tauri/CLI exercise against an isolated test destination/interface (no pre-existing real routes); inspect journal and `Get-NetRoute` before/after.
- **Reason elevated execution is required:** Windows requires administrator elevation for `CreateIpForwardEntry2`/`DeleteIpForwardEntry2` host-route mutations.
- **Changes made:** one temporary owned `/32` or `/128` host route plus its journal record under `%APPDATA%\RadialLauncher\network_path_routes.json`; restored explicitly in the same run.
- **Rollback:** explicit Restore from **Advanced → Network Path** (`Restore all owned routes`), then verify the temporary host route and journal record are absent.
- **Status:** **Not executed** (requires separate approval). Unit/mock journal tests pass; read-only adapter/route smoke tests only were run.

## NP-APPROVAL-02 — Live Relay/SOCKS5, Remote Peer, and Anti-Cheat Validation (Pending Approval)

- **Objective:** Validate live direct/SOCKS5 UDP relay behavior with explicitly configured local test endpoints and confirm custom remote peers stay rejected with `RemoteModeDisabled`; any anti-cheat-protected game check requires explicit owner approval and a disposable account.
- **Reason approval is required:** live network traffic, installed service/agent interaction, and anti-cheat games are outside automated test scope; loopback simulation is not a live-traffic or anti-cheat result.
- **Rollback:** stop any explicitly started simulation/relay, restore any explicitly created owned routes from Advanced, and leave Guard off (`Stop Guard`/`guard-cli off` if explicitly started).
- **Status:** **Not executed** (requires separate approval). No interception/driver/injection/hooking and no guaranteed ping improvement is claimed.
