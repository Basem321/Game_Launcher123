# Lower the Ping! — Local Anti-Spike Mode Design

Status labels used below: **BUILT** (code exists and compiles), **AUTO-TESTED**
(covered by automated tests), **LIVE-PENDING** (requires an owner-run live
check), **BLOCKED-OWNER** (needs an owner-provided asset/account/approval),
**NOT DONE**.

> **No base ISP or server ping improvement is claimed.** Local Anti-Spike Mode
> is a local switch that coordinates with RadialGuard to reduce ping spikes,
> jitter, and bufferbloat caused by background apps on this PC.

## Scope and non-goals

Radial Launcher is 100% local and $0 cost. Lower the Ping! is an optional,
opt-in **Local Anti-Spike Mode**:

- It never installs a kernel or TUN/TAP driver, WinDivert, Npcap, or WFP
  callouts.
- It never injects DLLs, reads game memory, opens handles on game or anti-cheat
  processes, or changes how a game is launched.
- It never changes default routes, DNS, firewall rules, adapters, or proxies.
- It never starts, stops, or reconfigures RadialGuard; Guard lifecycle stays
  owned solely by the `game_guard_enabled` setting.
- It runs no VPS, remote relay server, hosted proxy, or paid API, and sends no
  probe traffic.

## Components

| Crate / module | Role | Status |
|---|---|---|
| `crates/network-path` (`radial-network-path`) | Read-only Windows IP Helper adapter enumeration (`GetAdaptersAddresses`) plus pure local spike-warning helper; no mutation, no probing, no routes | BUILT / AUTO-TESTED |
| `crates/launcher-ui` (`lower_ping_commands.rs`, `lower_ping_consent*.rs`, `lower_ping_consent_commands.rs`, `guard_probe.rs`) | Transactional switch, Local Anti-Spike status, per-game anti-cheat consent, read-only Guard service probe, read-only local diagnostics | BUILT / AUTO-TESTED |
| `crates/guard-service`, `crates/guard-agent` | RadialGuard adaptive exclusions and background-traffic actions; never opens, suspends, throttles, or re-prioritizes the game | BUILT / AUTO-TESTED |
| `assets/data/anti_cheat_registry.json`, `crates/core/src/guard/anti_cheat*.rs` | Shipped anti-cheat registry and read-only consent policy shared by launcher and Guard | BUILT / AUTO-TESTED |
| `crates/launcher-ui/ui/modules/lower-ping.js`, `lower-ping-game-consent.js`, `network-path-panel.js` | Main-view switch, consent dialog, read-only diagnostics panel | BUILT / AUTO-TESTED |

## Switch transaction

The main view keeps the wheel, cards, details, Play, and one accessible
`Lower the Ping!` switch (`#lowerPingToggle`, `role="switch"`). Both ON and OFF
go through `set_lower_ping_enabled` (`lower_ping_commands.rs`):

- **ON:** write only `LowerPingEnabled=true`, verify; then write only
  `network_path_engine=true`, verify. If the second write fails, rewrite and
  verify only the previous `LowerPingEnabled` value.
- **OFF:** write only `LowerPingEnabled=false`, verify. `network_path_engine`
  and Guard settings are untouched.
- The switch never invokes Guard commands, routes, profiles, secrets, network
  adapters, or elevation.

Every cooperating process that reads or writes `settings.json`/`features.json`
acquires `settings_tx::lock_settings_transaction()`: a Windows named mutex
keyed by the canonical data directory, then the in-process transaction mutex.
Writes are field-scoped (`settings_fields.rs`), preserving unrelated and
unknown keys. Existing JSON files containing removed flags (`lower_ping_remote`,
the old steering flag, legacy media-proxy fields, etc.) still load: unknown
keys are ignored by deserialization and preserved on field-scoped writes.
Cross-file
persistence is best-effort compensation: a crash between the two files leaves
a detectable degraded state that OFF then ON recovers. Separate-OS-process
tests live in `lower_ping_cross_process_*.rs`.

## Honest UI states

The UI shows only these truthful states:

| State | Condition |
|---|---|
| `Off` | `LowerPingEnabled` is false |
| `Needs Guard` | Switch is on, but the `RadialGuard` service is not running |
| `Active (Local Anti-Spike)` | Switch is on, `network_path_engine` is on, Guard is running, and the selected game is not blocked |
| `Degraded` | Switch is on but `network_path_engine` is off or status cannot be verified |
| `Blocked by anti-cheat policy` | A detected anti-cheat provider has no explicit per-game consent |

`Active` is never shown without Guard. The visible note states that Local
Anti-Spike Mode is a local switch only, uses no kernel driver, packet
interception, remote relay, VPS, route change, or traffic simulation, and does
**not** lower base ISP/server routing ping. Guard, when running, may reduce
local spikes caused by background processes on the same PC.

## Guard coordination

RadialGuard (see `docs/GUARD_DESIGN.md`) measures gateway/internet/game RTT and
per-process ETW byte rates during an active game session. It can throttle
upload or temporarily suspend a proven background offender so local ping
spikes, jitter, and bufferbloat subside, and rolls every change back LIFO.

- The `ProtectedList` deny list always wins.
- VPN/tunnel owners, active audio sessions, the foreground owner, services,
  other sessions, security tools, and unverifiable processes are excluded.
- The launcher may receive a TCP-only throttle when measured as the culprit and
  is never suspended.
- The game and anti-cheat processes are never opened, suspended, throttled, or
  re-prioritized, and nothing is ever killed.
- Tuning (DSCP, `TcpAckFrequency`, `CPMINCORES`) stays disabled until
  `%ProgramData%\RadialGuard\tuning_gate.json` proves at least three randomized
  A/B runs and ≥10% p95 improvement on this machine.

## Read-only local diagnostics

`lower_ping_local_status` returns the switch/feature state, `guardRunning`,
`degraded`, `blockedByAntiCheat`, per-game consent status, and a
`localDiagnostics` object. Advanced → Network Path exposes three read-only
commands:

| Command | Result |
|---|---|
| `network_path_status` | Feature flag, boundary note, and presence-only booleans for legacy files (`network_path.json`, `network_path_secrets.json`, `network_path_routes.json`); files are never parsed or written |
| `network_path_list_adapters` | Read-only Windows IP Helper adapter snapshot (name, index, oper status, MTU, tunnel-like flag, addresses, gateways, stable change signature) |
| `network_path_diagnostics` | Adapter summary, local spike warnings, and RTT/jitter/loss probe status |

Local spike warnings are derived purely from the adapter snapshot and current
behavior: Wi-Fi active, VPN/tunnel active, multiple active adapters, no
operational adapter, and a general background-download/streaming/update note.

The RTT/jitter/loss probe status is honest and read-only:
`status: "not_run"`, `available: false`, null `rtt_ms`/`jitter_ms`/
`loss_percent`. The launcher never sends probe traffic; RadialGuard owns local
RTT sampling while the service is running. No diagnostic command mutates
adapters, routes, DNS, firewall, or game processes, and none requires admin.

## Anti-cheat consent

- `assets/data/anti_cheat_registry.json` lists anti-cheat providers and
  markers; `radial-core::guard::anti_cheat` and `anti_cheat_consent` implement
  the read-only policy.
- Activating Local Anti-Spike Mode for a game with a detected provider requires
  explicit per-game consent acknowledging every detected provider. Consent is
  never automatic and can be withdrawn at any time.
- Consent is stored in `%APPDATA%\RadialLauncher\lower_ping_remote.json` (the
  legacy filename and `{schema_version, game_consents}` schema are kept so
  existing stores and Guard's read-only policy keep working). Legacy keys such
  as `peer` are ignored, and unrelated keys are preserved.
- A corrupt or unsupported consent store fails closed for detected games.
- Commands: `lower_ping_anti_cheat_status`, `lower_ping_set_game_consent`;
  permissions: `lower_ping_anti_cheat_status.toml`,
  `lower_ping_set_game_consent.toml`, `set_lower_ping_enabled.toml`.

## Removed surfaces (D-LOCAL-ONLY)

Per the owner decision recorded in `docs/DECISIONS.md` (`D-LOCAL-ONLY`), the
paid/hosted/driver-backed stack was permanently removed:

- The standalone remote-relay server crate and its Docker/systemd assets.
- The elevated traffic-steering helper crate (bundled TUN driver loader, NAT,
  route journal) and all of its helper binaries.
- The network-path remote, relay, route, simulation, probing, protocol, and
  multipath modules.
- Launcher commands/files for remote peers, steering, route apply, secrets, and
  simulation, plus their permission TOMLs and the relay UI panel.
- The relay-setup and proxy docs, the hosted proxy directory, and the relay A/B
  and steering verification scripts.

## Honest limits

- **AUTO-TESTED:** switch transaction/rollback, cross-process locking, legacy
  JSON compatibility, Guard-only Active gating, anti-cheat consent fail-closed,
  read-only adapter diagnostics and warnings, and the JS UI contracts.
- **LIVE-PENDING:** a real game session with RadialGuard running to confirm
  Local Anti-Spike behavior on owner hardware (`docs/LIVE_CHECKLIST.md`).
- **NOT DONE (by design):** kernel or TUN/TAP drivers, WinDivert, Npcap, WFP
  callouts, DLL injection, game-memory access, game-process handles, route/DNS/
  firewall changes, VPS/remote relay, hosted proxy, and paid certificates.
- No ping improvement is claimed, and none should be inferred from the switch
  label alone.
