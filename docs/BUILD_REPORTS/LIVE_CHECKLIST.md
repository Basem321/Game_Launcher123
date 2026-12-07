# Live Verification Checklist (User-Run)

These items require interactive desktop / Administrator privileges and were **not** executed by the agent:

1. **P2-LIVE-01 — 2-Minute Idle Telemetry Check (Admin)**
   - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\p2-verify-idle-telemetry.ps1`
   - Expected: 0 `TELEMETRY ICMP_PROBE` entries over 120s while Guard is inactive.
2. **P9-LIVE-01 — Elevated Installer, ETW Demand-Start & Uninstall Lock Guard (Admin)**
   - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-all.ps1`
   - Expected: `RadialGuard` installed & Running; `RadialGuardKernelProcess` is `False` while idle; `uninstall.ps1` refuses exit when `journal.json` is locked.
3. **P9-LIVE-02 — User A/B Ping & Memory Sample (Non-Admin)**
   - Commands:
     - `powershell -ExecutionPolicy Bypass -File .\scripts\user\ping-ab.ps1 -Label baseline`
     - `powershell -ExecutionPolicy Bypass -File .\scripts\user\mem-sample.ps1`
4. **P9-LIVE-03 — Real-Game Session & Tauri Click-Through Check (Non-Admin, Interactive Desktop)**
   - Launch `launcher-ui.exe` with `use_tauri_launcher=true`, verify transparent mascot window passes clicks through (`set_ignore_cursor_events(true)`), and run `.\scripts\user\game-session.ps1` during a non-VALORANT game session.
   - **VALORANT:** Do not test with VALORANT unless explicitly approved.
5. **A-LIVE-01 — Adaptive RTT / Load Calibration (User, External Traffic)**
   - Command: `powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-calibrate.ps1 -Targets 1.1.1.1 -GameHost <game-server-ip> -DurationSeconds 60 -Loads none,upload,download,both`
   - Expected: JSON reports under `docs/BUILD_REPORTS/adaptive/`; no system changes. See `PENDING_APPROVALS.md`.
6. **A-LIVE-02 — Adaptive Tuning A/B & Gate Write (Admin)**
   - Commands: `.\scripts\user\adaptive-tuning-ab.ps1` for one candidate, then `.\scripts\admin\calibrate-tuning.ps1 -ReportPath <report> -Apply`.
   - Expected: gate written only if every target improved ≥10% over ≥3 randomized rounds; otherwise refused.
7. **A-LIVE-03 — Adaptive Full Rollback (Admin)**
   - Command: `.\scripts\elevated\verify-all.ps1` plus a simulated service crash with an active session.
   - Expected: QoS, registry, and power values restored 100%; `journal.json` empty.
8. **A-LIVE-04 — Kernel Anti-Cheat Game (Owner Approval Only)**
   - **Blocked by default.** Do not run on VALORANT/Vanguard, EAC, or BattlEye games without explicit owner approval and a disposable account.
