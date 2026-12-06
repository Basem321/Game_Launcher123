# Pending Approvals

## P2-LIVE-01 — Two-minute idle telemetry measurement

- **Objective:** Verify that the newly built `RadialGuard` service records zero `TELEMETRY ICMP_PROBE` entries during 120 seconds with Guard inactive and no metrics requests.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\p2-verify-idle-telemetry.ps1`
- **Reason elevated execution is required:** The check temporarily replaces the installed service executable and stops/starts the Windows service.
- **Changes made during the check:** The installed service binary is backed up, replaced with the Release build, and the service is restarted for the measurement. An evidence file is written under `docs/BUILD_REPORTS/live/`.
- **Rollback:** The script restores the backed-up service executable, restores the service's original Running/Stopped state, and removes its temporary backup in `finally`.
- **Status:** Not executed. No administrator command was run during P2.

## P9-LIVE-01 — Full elevated service, ETW demand-start, and uninstall-lock verification

- **Objective:** Verify `installer/install.ps1` deployment, confirm `RadialGuardKernelProcess` ETW session is stopped when idle, and confirm `installer/uninstall.ps1` refuses uninstall if `journal.json` is locked.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-all.ps1`
- **Reason elevated execution is required:** Installs/restarts the Windows service under `%ProgramFiles%\RadialGuard` and `%ProgramData%\RadialGuard` and queries kernel ETW sessions via `logman.exe`.
- **Changes made during the check:** Installs/restarts `RadialGuard` and writes verification output to `docs/BUILD_REPORTS/live/verify-all.txt`.
- **Rollback:** Run `powershell -ExecutionPolicy Bypass -File .\installer\uninstall.ps1` (or re-run `.\installer\install.ps1`).
- **Status:** Not executed. No administrator command was run during C6.

## N-01 — HKLM Registry Key Create/Rollback Live Check (Admin)

- **Objective:** Verify creating a missing HKLM key under `HKLM\SOFTWARE\RadialGuardTest\N01Probe`, writing `REG_DWORD`, keeping non-empty keys, and deleting empty keys on rollback.
- **Exact command:** `powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-registry-key-create.ps1`
- **Reason elevated execution is required:** Writes and deletes a temporary test key under `HKLM\SOFTWARE\RadialGuardTest`.
- **Changes made during the check:** Creates `HKLM\SOFTWARE\RadialGuardTest\N01Probe` temporarily and writes `docs/BUILD_REPORTS/live/verify-registry-key-create.txt`.
- **Rollback:** The `finally` block removes `HKLM\SOFTWARE\RadialGuardTest` recursively.
- **Status:** Not executed. Unit tests cover the same Windows Registry APIs under `HKCU\Software\RadialGuardUnitTest_*`.
