# Game Guard process detection fallback design

## Current probe

On 2026-11-27, the WMI subscription was attempted from a non-elevated PowerShell session (`Elevated=False`) with:

```powershell
Register-WmiEvent -Namespace 'root\cimv2' -Query 'SELECT * FROM Win32_ProcessStartTrace'
```

It failed before the probe process was started: `Access denied` (`Register-WmiEvent` surfaced HRESULT `0x80131501`). This establishes that the current machine/account cannot use this subscription as the agent's non-admin event source. No game process was started or inspected.

## Alternatives

| Design | Event coverage | Privilege and cost | Limits |
|---|---|---|---|
| Service ETW forwarding | Kernel-Process process start and stop events, forwarded by `guard-service` to the user agent over the local pipe | The existing service already owns an elevated ETW session. The agent remains unelevated; service-to-agent delivery needs a narrowly scoped pipe message. ETW session control is restricted to elevated administrators, Performance Log Users, or service identities. | Adds event decoding and a pipe notification path to the service. The PID must come from the event payload, not the ETW header, as established in M2. |
| Agent `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` | Foreground-window changes; the callback provides the foreground `HWND` and can resolve its PID | Runs in the user agent with an out-of-context hook and a message loop; no process injection is needed. | It reports focus changes, not process start/stop. Background games and games that start without becoming foreground can be missed; it is a focus/fullscreen signal, not a complete lifecycle source. |

## Recommendation and boundary

Use service ETW process start/stop events as the authoritative lifecycle source and forward only `{pid, started_or_stopped}` notifications to the agent. Keep the agent responsible for matching notifications against its discovered-game list and existing protected-process rules. Consider the foreground hook only as a supplemental signal for foreground/fullscreen scoring. Do not implement either change until this design is reviewed.

This is a design only: no detector, service, IPC, UI, or process-handling code was changed for the probe result.

## Current Implementation Notes (Updated)

- **Crates & Binaries:** `guard-service` (SYSTEM Windows Service), `guard-agent` (non-admin user-session agent), `guard-cli` (CLI), `radial-ipc` (wire protocol + shared overlapped pipe server), and `radial-core::guard` (policy, catalog, profiles, journal, telemetry analysis).
- **Storage Split:** Service-owned `config.json`, `catalog.json`, `profiles.json` (+ `profiles.json.bak`), and `journal.json` (+ `journal.json.bak`) live under `%ProgramData%\RadialGuard` (release builds ignore `RADIAL_GUARD_DATA_DIR`). User Guard preferences (`profile`, `manual_exes`, `activation_threshold`, `check_graphics_dll`) live in `%APPDATA%\RadialLauncher\guard.json`.
- **Three Named Pipes & SDDL:**
  - `\\.\pipe\RadialGuard` (service), `\\.\pipe\RadialGuardEvents` (service-to-agent ETW events), and `\\.\pipe\RadialGuardAgent` (UI-to-agent) all use overlapped I/O with bounded timeouts and explicit SDDL (`0x00120183`: `FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES | READ_CONTROL | SYNCHRONIZE` — omitting `FILE_APPEND_DATA`/`FILE_CREATE_PIPE_INSTANCE`, `WRITE_DAC`, and `WRITE_OWNER`).
- **IPC Contract:** `GameStarted { exe_hint, profile }` (no client `pid`), `Off`, `Status`, `DryRun { profile }`, `GetMetrics`, `AgentHeartbeat`, `Recover`, and `RecoverForceClear` (elevated CLI only). `AddUserProtected`/`AddUserThrottle` remain CLI-only (`N-10`).
- **ETW & Anti-Cheat Safety:** `guard-service` owns `RadialGuardKernelProcess` ETW (demand-gated, with exponential backoff retry and `Status.warnings` reporting), converts NT device paths (`\Device\HarddiskVolumeN\...`) via `QueryDosDeviceW` in `guard-agent` (`N-07`), defaults to two-signal activation (`in_discovered_library = +3`, threshold `4`, `N-08`), and disables `TH32CS_SNAPMODULE` (`check_graphics_dll = false`, `N-09`) by default.
- **`RebootPending` Behavior:** When Windows Update servicing or `RebootPending` is detected, update-download services (`BITS`, `UsoSvc`, `wuauserv`) are safely skipped to avoid corrupting pending OS updates.

## Adaptive Bandwidth Guard (v3)

The adaptive extension runs only inside `guard-service`; `guard-agent` and the UI
may send only `ProtectApp { exe }` and `RestoreOffender { id }` (both validated,
and the agent whitelist is exact). Decisions are measurement-driven and fail
closed.

### Signals

- Gateway, internet (`1.1.1.1` by default), and game RTT sampled once per second;
  the controller uses the median of the last five samples and ignores
  unreliable windows.
- Per-process ETW byte rates over 3 s and 10 s windows, including UDPv4 and
  UDPv6, with process identity (`start_time` + image path) verified before any
  action.
- Probes for tunnel/VPN adapters, default route changes, DNS ownership,
  anti-cheat/security tools, service identity, and active console session.
- Foreground owner and active audio sessions are read by `guard-agent` in the
  interactive session and reported to the service. The service's own
  `GetForegroundWindow` and Core Audio enumeration run in session 0 and see the
  wrong desktop, so they are only a fallback when no fresh agent report exists.
- A persisted idle baseline under `%ProgramData%\RadialGuard\` is trusted for a
  later session when it is younger than 24 hours; otherwise the first session
  measures only. The baseline is the last 30 s of idle samples before
  `GameStarted` (or the saved baseline), never taken from inside the session.
- Diagnostic-only signals (never mutate anything): default-route/interface-metric
  changes when multiple interfaces are active, and a one-time DNS lookup timing
  at session start. Slow DNS is reported as a warning; DNS settings are never
  changed. There are no user sensitivity modes — constants live in
  `adaptive/constants.rs`, and the user only has "never touch this app"
  (`ProtectApp`) and "restore" (`RestoreOffender`).

### In-session context (agent → service)

`Request::SessionContext` carries `active_audio_pids` (only
`AudioSessionStateActive` render sessions, at most 64 PIDs) and one optional
`foreground_pid`. The agent samples once per second while a Guard session is
active, sends immediately on change and at most every 3 s otherwise, sends one
empty report when the session ends, and sends nothing while idle.

The service applies four gates before a report can affect a decision:

1. The client must be `guard-agent.exe` under the installed RadialGuard
   directory; every pipe client already has to pass that path check.
2. The logon session is derived from the pipe (`ProcessIdToSessionId`), and the
   payload has no session field at all. It must equal
   `WTSGetActiveConsoleSessionId`.
3. PIDs at or below 4 are dropped, duplicates are removed, and the list is
   capped at 64.
4. The report expires after 5 s. A stale or foreign-session report protects
   nothing.

A fresh report **replaces** the session-0 probe for these two signals. An empty
report means the user's desktop has no foreground window or active audio
session; the service does not fall back to its own session-0 window. The PIDs
are exclusion inputs only: they can prevent a throttle or suspension and are
never used to target a process. Reports are logged as `SESSION CONTEXT` lines
for calibration evidence.

### Exclusions (deny list always wins)

`ProtectedList` remains authoritative. Also excluded: VPN/tunnel owners, active
audio sessions (local or freshly reported by the agent), the foreground owner,
services, other sessions, security tools, and processes whose identity cannot be
verified. The shipped tunnel-owner list is
`assets/data/tunnel_processes.json`, backed by generic tunnel/TAP/Wintun adapter
detection. Browsers are throttled only as a
whole process and suspended only when the command line proves the
`network.mojom.NetworkService` utility process. The launcher
(`RadialLauncher.exe`) may receive a TCP-only throttle when measured as the
culprit; its UDP game traffic is untouched and it is never suspended. The game
process is never opened, suspended, throttled, or re-prioritized.

### Ladder and causal experiment

Only when the median RTT is degraded versus baseline: rank candidates by
measured bytes and memory (`3 × tx + rx`, plus a conviction bonus, an
innocent penalty, and a recent-start bonus; all in `constants.rs`), apply a
256 kbps upload throttle, then (for download/balanced load only) suspend the
proven offender. Every stage has a 10 s measurement window. If ping does not
improve, the action is rolled back immediately and the process is remembered
as innocent; if ping improves, the action is kept until the session ends or
RTT stays normal long enough to restore gradually (with hysteresis against
flapping). Limits per incident: at most 3 candidates tried, at most 2 active
actions, 30 s cooldown between experiments. If every experiment fails, nothing
is left applied and the report records an external cause.

### Memory, decision log, and transparency

- `adaptive_memory.json` under `%ProgramData%\RadialGuard\` stores per-executable
  conviction/innocence counts (exe name + path hash, no personal paths), capped
  at 200 entries; innocence expires after 10 minutes. A corrupt file is treated
  as empty (this is an optimization, not a security control).
- The decision report sent with `Status` records time, exe, action, ping
  before/after, bytes, reason, and any session tunings. The Guard panel shows
  active actions with Restore / "never touch" controls, external-cause notes,
  and the first-suspension notification.

### Tuning gate

DSCP 46 for game traffic, DSCP 8 for a proven offender, `TcpAckFrequency=1` on
the active interface, and `CPMINCORES=100` on AC are **disabled unless**
`%ProgramData%\RadialGuard\tuning_gate.json` proves at least three randomized
A/B runs and at least 10% p95 improvement. The registry/value allowlist is
hardcoded; `TCPNoDelay`, EEE/power-saving changes, adapter restarts, and any
game priority/affinity change are forbidden. Tuning is written only by
`scripts/admin/calibrate-tuning.ps1` after the user measurement scripts produce
a report. Removed/forbidden candidates: `TCPNoDelay` on the interface (no effect
on application sockets), EEE or NIC power-saving changes during a session
(would need a one-time installer action with explicit owner approval), any
`Restart-NetAdapter`/link reset, and any game priority or affinity change.

### Journal, rollback, and UI

Every mutation is journaled with `fsync` before it is applied (`QosPolicy`,
`ProcessSuspended`, `TuningRegistry`, `CoreParking`); rollback is LIFO and runs
immediately on apply failure. The journal is empty after a successful session,
a failed session, or a simulated crash. New journal fields default for backward
compatibility with older `journal.json` files. The Guard panel (behind
`features.guard_controls`) shows active actions with Restore / Protect buttons,
baseline and current RTT, external-cause notes, gated tunings, and a first
suspension notice.

### Guarantee boundary

This feature does not fix ISP congestion, Wi-Fi jitter, or remote-server
problems; it records such causes instead of acting. It installs no kernel
driver, performs no adapter reset, opens no handle to the game or anti-cheat
processes, and never kills a process. Live tuning and anti-cheat-game tests
require explicit owner approval and are listed in
`docs/LIVE_CHECKLIST.md` (approval log).

## Microsoft references

- [Controlling Event Tracing Sessions](https://learn.microsoft.com/en-us/windows/win32/etw/controlling-event-tracing-sessions) — identities permitted to control ETW sessions.
- [SetWinEventHook](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook) — out-of-context callback and message-loop requirements.
- [Event Constants](https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants) — `EVENT_SYSTEM_FOREGROUND` event parameters.
