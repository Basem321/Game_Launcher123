# Adaptive Bandwidth Guard — Calibration Report

Status: **measurement scripts added; no live or administrator run has been
executed.** No performance improvement is claimed. Tuning remains disabled by
default because `%ProgramData%\RadialGuard\tuning_gate.json` is absent on a
clean install.

Date: 2026-12-06
Spec: `Adaptive_Bandwidth_Guard_Prompt_v3.md`, Section 8.

## Why this report has no live numbers

The completion rules forbid running elevated checks, network load, or tests on
games protected by kernel anti-cheat without owner approval. All calibration
scripts are therefore recorded in
[`PENDING_APPROVALS.md`](PENDING_APPROVALS.md) and have not been run. The only
executed checks are the automated Rust/C# unit, integration, and property tests
(see the Status Report).

## Measurement scripts

| Script | Privilege | Purpose | Writes |
|---|---|---|---|
| `scripts/user/adaptive-rtt.ps1` | user | Gateway / internet / game RTT: median, mean, P95, P99, jitter, spikes, loss | Optional JSON |
| `scripts/user/adaptive-load.ps1` | user | Sustained upload, download, or both | Console + objects |
| `scripts/user/adaptive-calibrate.ps1` | user | Phases: guard-off/on × none/upload/download/both; wraps the two scripts above | `docs/BUILD_REPORTS/adaptive/*.json` |
| `scripts/user/adaptive-tuning-ab.ps1` | user | Randomized, repeated A/B for one tuning candidate; owner supplies enable/disable commands | `docs/BUILD_REPORTS/adaptive/tuning-*.json` |
| `scripts/admin/calibrate-tuning.ps1` | **admin** | Validates a report and writes the gate only when every target improved ≥10% over ≥3 rounds | `%ProgramData%\RadialGuard\tuning_gate.json` (`.bak` backup) |

Example (owner runs, not automated):

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\user\adaptive-calibrate.ps1 `
  -Targets 1.1.1.1 -GameHost <game-server-ip> -DurationSeconds 60 `
  -Loads none,upload,download,both `
  -GuardOnCommand '<exact guard-cli game-start command>' `
  -GuardOffCommand '<exact guard-cli off command>'
```

## Constant provenance

`constants.rs` marks every value that has not yet been confirmed on this
machine with `[UNMEASURED]`. These are conservative safety bounds, not measured
optima. The table maps each value to the run that must confirm it; run IDs are
to be filled from the JSON files produced by the scripts above.

| Constant | Value | Current provenance | Confirming run |
|---|---:|---|---|
| `DEGRADE_THRESHOLD_MS` | 20 | M3 observed 65 → 298 ms during a 25 MB download | `adaptive-calibrate` idle vs load |
| `DEGRADE_TIMEOUT_MS` | 5000 | `[UNMEASURED]` safety bound | `adaptive-calibrate` spike duration |
| `MIN_CANDIDATE_BPS` | 400000 | M1/M3 25 MB transfer, multi-Mbps | `adaptive-load` measured bps |
| `MEASURE_WINDOW_MS` | 10000 | `[UNMEASURED]` sampler + queue drain | `adaptive-calibrate` response time |
| `IMPROVEMENT_RATIO` | 0.20 | M1 p95 265 → 78 ms (>70%) | per-candidate A/B |
| `NEAR_BASELINE_MARGIN_MS` | 15 | `[UNMEASURED]` M3 idle median 65 ms | idle baseline distribution |
| `MAX_CANDIDATES_PER_INCIDENT` | 3 | `[UNMEASURED]` disruption cap | scenario runs |
| `MAX_ACTIVE_ACTIONS` | 2 | `[UNMEASURED]` safety bound | scenario runs |
| `EXPERIMENT_COOLDOWN_MS` | 30000 | `[UNMEASURED]` oscillation bound | scenario runs |
| `RESTORE_STABLE_MS` | 30000 | `[UNMEASURED]` safety bound | scenario runs |
| `RESTORE_HYSTERESIS_MS` | 20000 | `[UNMEASURED]` hysteresis bound | scenario runs |
| `OFFENDER_THROTTLE_KBPS` | 256 | M1/M3 `steamwebhelper.exe` restored ping | `adaptive-calibrate` upload scenario |
| `SCORE_TX_WEIGHT` / `SCORE_RX_WEIGHT` | 3 / 1 | M3 bufferbloat was upload-driven | candidate ranking review |
| `TUNING_MIN_RUNS` | 3 | `[UNMEASURED]` gate floor | `adaptive-tuning-ab` rounds |
| `TUNING_MIN_IMPROVEMENT_PCT` | 10 | `[UNMEASURED]` gate floor | `adaptive-tuning-ab` summary |

DSCP 46/8, `TcpAckFrequency=1`, and `CPMINCORES=100` are **not** applied by
default; they are candidates only. No number in this table authorizes enabling
them.

## Required scenarios (pending owner run)

| Scenario | Expected behavior | Evidence to attach |
|---|---|---|
| Innocent app causing no RTT change | Accused, measured, restored, remembered innocent | `calibration-*.json` + decision log |
| Guilty upload (cloud sync) | Throttle 256 kbps; DSCP 8 only if gated | action + ping before/after |
| Guilty download (torrent/browser) | Suspend only the proven offender/network service | action + restore |
| Launcher TCP during game UDP | TCP-only throttle; game UDP unchanged; never suspended | flow evidence + ping |
| VPN/tunnel carrying all load | No action; exclusion logged | no-action decision |
| Concurrent voice call | Audio session untouched | no-action decision |
| External ISP/Wi-Fi cause | No action; `external_cause` recorded | note in Status |
| Session end and simulated crash | QoS, registry, power restored 100%; journal empty | journal + before/after values |

## Tuning gate procedure

1. Run `adaptive-tuning-ab.ps1` for one candidate at a time with the owner's
   exact enable/disable commands; keep the default randomized order and ≥3
   rounds.
2. Review `docs/BUILD_REPORTS/adaptive/tuning-*.json`. If any target regresses,
   stop.
3. Run `scripts/admin/calibrate-tuning.ps1 -ReportPath <report>` without
   `-Apply` to preview; then re-run with `-Apply` as administrator.
4. Delete `tuning_gate.json` to disable all tuning again; the service fails
   closed on a corrupt or unreadable gate.

## Rollback expectations

- QoS policies are journaled before creation and removed on restore/rollback.
- `TcpAckFrequency` is journaled with its original value/absence before write.
- `CPMINCORES` is read from the active AC scheme and restored on rollback.
- Suspensions are resumed by PID + start time; a reused PID is never resumed.
- The journal is the source of truth after a service restart or crash.
