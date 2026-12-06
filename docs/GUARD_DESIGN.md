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

## Microsoft references

- [Controlling Event Tracing Sessions](https://learn.microsoft.com/en-us/windows/win32/etw/controlling-event-tracing-sessions) — identities permitted to control ETW sessions.
- [SetWinEventHook](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook) — out-of-context callback and message-loop requirements.
- [Event Constants](https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants) — `EVENT_SYSTEM_FOREGROUND` event parameters.
