# Pending Approvals

## P2-LIVE-01 — Two-minute idle telemetry measurement

- **Objective:** Verify that the newly built `RadialGuard` service records zero `TELEMETRY ICMP_PROBE` entries during 120 seconds with Guard inactive and no metrics requests.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\p2-verify-idle-telemetry.ps1`
- **Reason elevated execution is required:** The check temporarily replaces the installed service executable and stops/starts the Windows service.
- **Changes made during the check:** The installed service binary is backed up, replaced with the Release build, and the service is restarted for the measurement. An evidence file is written under `docs/BUILD_REPORTS/live/`.
- **Rollback:** The script restores the backed-up service executable, restores the service's original Running/Stopped state, and removes its temporary backup in `finally`.
- **Status:** Not executed. No administrator command was run during P2.
