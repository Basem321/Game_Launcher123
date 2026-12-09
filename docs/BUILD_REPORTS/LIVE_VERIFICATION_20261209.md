# Live Verification — 2026-12-09 (Elevated)

> Raw logs are under `docs/BUILD_REPORTS/live/` (gitignored). This report is the
> tracked, sanitized summary. Host-specific paths are omitted.

## Build verified

Release build from:

```powershell
cargo build -p guard-service -p guard-cli -p guard-agent --release
```

2026-12-09 09:51 local. The installed binaries were compared byte-for-byte with
`target\release` after the run and matched.

| Binary | SHA-256 |
|---|---|
| `guard-service.exe` | `A89058531F4FF289681A037257B4C4D2B75D6A1CA7F4C696B4391E02E0FF0DDF` |
| `guard-cli.exe` | `4492BB7E9A9B5B2698AA8965A68234715B707C8211B5699E715ED0887484C49C` |
| `guard-agent.exe` | `BEE3B2FA27828D760F1C469495C412A79EF4416062A3BABD8D38A94A214CA927` |

## Commands

```powershell
cargo build -p guard-service -p guard-cli -p guard-agent --release
powershell -ExecutionPolicy Bypass -File .\scripts\elevated\verify-pending.ps1
```

`verify-pending.ps1` ran `verify-all.ps1` (P9-LIVE-01), then
`p2-verify-idle-telemetry.ps1` (P2-LIVE-01), then
`verify-registry-key-create.ps1` (N-01) in one elevated session. Summary:
`failures: 0`.

## Results

### P9-LIVE-01 — PASS

- `Service Status: Running`
- `RadialGuardKernelProcess running while idle: False`
- `Uninstall while journal locked: refused (Refusing uninstall: rollback journal
  remains at %ProgramData%\RadialGuard\journal.json; preserve service and data until
  recovery completes.)`
- `journal.json` did not exist before the run, so `verify-all.ps1` created a valid
  synthetic empty journal, held it with `FileShare.None`, ran
  `installer\uninstall.ps1`, and removed the synthetic file afterwards. A pre-existing
  journal is never deleted.
- The refused uninstall stopped `guard-agent`; the script restarted it:
  `guard-agent running after check: True`.
- Post-run state: service Running, agent running, `journal.json` absent.

### P2-LIVE-01 — PASS

- Duration: 120 s with Guard inactive.
- `ICMP probe log lines: 0` (expected 0).
- Raw evidence: `live/P2_idle_telemetry_20261209-100923.txt`.

### N-01 — PASS

- Created `HKLM\SOFTWARE\RadialGuardTest\N01Probe`, wrote `REG_DWORD`, kept the key
  while another value remained, deleted the empty key, and removed the
  `HKLM\SOFTWARE\RadialGuardTest` root in `finally`.
- Post-run check: probe key absent.
- Raw evidence: `live/verify-registry-key-create.txt`.

### P9-LIVE-02 (idle portion) — PASS

- Combined Private Working Set: `guard-service` 0.92 MB + `guard-agent` 1.28 MB =
  **2.20 MB** (target `< 15 MB`); total Working Set 17.05 MB.
- Ping baseline: 30 samples, mean 74.8 ms, median 76 ms, P95 78 ms, 0% loss.
- Raw evidence: `live/P9-LIVE-02-idle-20261209.json`.
- Gameplay A/B remains pending.

### Pipe squatting (non-elevated) — PASS

- `\\.\pipe\RadialGuard`, `\\.\pipe\RadialGuardEvents`, and `\\.\pipe\RadialGuardAgent`
  all refused a second instance from a Medium-integrity session
  (`UnauthorizedAccessException: Access to the path is denied.`).
- Raw evidence: `live/pipe-squat-20261209-093754.json`.

## Script changes made for this run

- `scripts/elevated/verify-all.ps1`: added the synthetic-journal lock test, an
  explicit `-RepoRoot`/`-SourceDir` path, a guarded uninstall call, and `guard-agent`
  restoration. It now writes `Result: PASS|FAIL` and exits non-zero on failure.
- `scripts/elevated/p2-verify-idle-telemetry.ps1`: replaced `Stop-Service` /
  `Start-Service` with `sc.exe` plus state polling, so a transient SCM error cannot
  leave the service stopped; the original Running/Stopped state is always restored.
- `scripts/elevated/verify-pending.ps1`: reads the new evidence lines and writes
  `live/verify-pending-latest.txt` as a stable completion marker.

## Remaining live gaps

- `P9-LIVE-02` gameplay A/B (real non-anti-cheat game, Guard ON/OFF).
- `M-03` NetQoS throttle A/B.
- `P9-LIVE-03` real-game session and Tauri click-through.
- `A-LIVE-04` kernel anti-cheat (blocked by default).
- Owner decisions `N-04/N-08/N-09/N-10/N-15/N-17/A-OWNER-01` and
  `BLOCKED-SECRETS` key rotation.
