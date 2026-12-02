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
