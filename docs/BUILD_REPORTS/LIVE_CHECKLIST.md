# Live Verification Checklist (User-Run)

> Last reconciled 2026-12-09. `PENDING_APPROVALS.md` is the status and evidence
> tracker; this file is the run guide. Items already executed are marked.
> The elevated run summary is `docs/BUILD_REPORTS/LIVE_VERIFICATION_20261209.md`.

1. **P2-LIVE-01 - 2-minute idle telemetry check (Admin)**
   - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\p2-verify-idle-telemetry.ps1`
   - Expected: 0 `TELEMETRY ICMP_PROBE` entries over 120s while Guard is inactive.
   - Status: **PASS on the current Release build (2026-12-09)**; 0 probe lines over
     120 s. Evidence: `docs/BUILD_REPORTS/live/P2_idle_telemetry_20261209-100923.txt`.

2. **P9-LIVE-01 - Elevated installer, ETW demand-start & uninstall lock (Admin)**
   - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-all.ps1`
   - Expected: `RadialGuard` installed & Running; `RadialGuardKernelProcess` is `False`
     while idle; `uninstall.ps1` refuses exit when `journal.json` is locked.
   - Status: **PASS on the current Release build (2026-12-09)**: service Running,
     ETW idle `False`, uninstall refused a locked journal (a synthetic journal was
     created for the test and removed afterwards), and `guard-agent` was restored.

3. **P9-LIVE-02 - User A/B ping & memory sample (Non-Admin)**
   - Commands:
     - `powershell -ExecutionPolicy Bypass -File .\scripts\user\ping-ab.ps1 -Label baseline`
     - `powershell -ExecutionPolicy Bypass -File .\scripts\user\mem-sample.ps1 -Samples 5 -IntervalSeconds 2`
   - Expected: combined `guard-service` + `guard-agent` Private Working Set below 15 MB.
   - Status: **idle portion passed 2026-12-09** (2.20 MB combined, ping mean 74.8 ms,
     0% loss); gameplay A/B still pending. Evidence:
     `docs/BUILD_REPORTS/live/P9-LIVE-02-idle-20261209.json`.

4. **P9-LIVE-03 - Real-game session & Tauri click-through check (Non-Admin, Interactive Desktop)**
   - Launch `launcher-ui.exe` with `use_tauri_launcher=true`, verify the transparent
     mascot window passes clicks through (`set_ignore_cursor_events(true)`), and run
     `.\scripts\user\game-session.ps1` during a non-VALORANT game session.
   - **VALORANT:** Do not test with VALORANT unless explicitly approved.
   - Status: pending (requires a real game and an interactive desktop).

5. **A-LIVE-01 - Adaptive RTT / Load Calibration (User, External Traffic)**
   - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-calibrate.ps1 -Targets 1.1.1.1 -GameHost <game-server-ip> -DurationSeconds 60 -Loads none,upload,download,both`
   - Expected: JSON reports under `docs/BUILD_REPORTS/adaptive/`; no system changes.
   - Status: **executed 2026-12-07**; results in `ADAPTIVE_CALIBRATION.md`.

6. **A-LIVE-02 - Adaptive Tuning A/B & Gate Write (Admin)**
   - Commands: `.\scripts\user\adaptive-tuning-ab.ps1` for one candidate, then
     `.\scripts\admin\calibrate-tuning.ps1 -ReportPath <report> -Apply`.
   - Expected: gate written only if every target improved >= 10% over >= 3 randomized rounds;
     otherwise refused.
   - Status: **executed 2026-12-07**; no candidate passed; `tuning_gate.json` is absent.

7. **A-LIVE-03 - Adaptive Full Rollback (Admin)**
   - Command: `.\scripts\elevated\verify-all.ps1` plus a simulated service crash with an active session.
   - Expected: QoS, registry, and power values restored 100%; `journal.json` empty.
   - Status: **executed 2026-12-07; 18/18 checks passed** on the installed build.

8. **A-LIVE-04 - Kernel Anti-Cheat Game (Owner Approval Only)**
   - **Blocked by default.** Do not run on VALORANT/Vanguard, EAC, or BattlEye games
     without explicit owner approval and a disposable account.
   - Status: blocked.

9. **Pipe Squatting (Non-Admin)**
   - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\user\verify-pipe-squat.ps1`
   - Expected: all three `RadialGuard` pipes refuse a second instance from a
     non-elevated session.
   - Status: **passed 2026-12-09**; evidence
     `docs/BUILD_REPORTS/live/pipe-squat-20261209-093754.json`.

10. **N-01 - HKLM registry key create/rollback (Admin)**
    - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-registry-key-create.ps1`
    - Expected: create/write/keep/delete semantics pass; `HKLM\SOFTWARE\RadialGuardTest`
      is removed afterwards.
    - Status: **passed 2026-12-09**; evidence
      `docs/BUILD_REPORTS/live/verify-registry-key-create.txt`.
