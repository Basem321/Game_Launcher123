# Network Path Engine — Feasibility and Technical Design

Status: implemented on `feature/user-mode-network-path-engine` (baseline
`cdb9144`), 2026-12-19.
The implementation and verification report lives in `NETWORK_PATH_ENGINE_REPORT.md`.
Any conflict between this document and verified code must be resolved in favor of the code and then documented here.

## 1. Feasibility review (Pass 1)

### What user mode can do

The engine can bind ordinary UDP/TCP sockets, accept datagrams deliberately sent to a loopback endpoint, encapsulate them for a configured peer, use an application's documented SOCKS5 UDP support, inspect adapters/routes through Windows IP Helper, and add or remove narrowly owned host routes after explicit confirmation.

### What user mode cannot do here

An ordinary launcher cannot transparently capture and reinject arbitrary packets from an unrelated game. UDP table ownership and ETW byte counts do not reveal a general remote UDP destination or packet payload. Multiple local sockets do not make a game multipath-compatible. A compatible application configuration and, for tunnel/multipath operation, a compatible receiving peer are mandatory.

The implementation therefore introduces no WinDivert, Wintun, TAP, Npcap/pcap, WFP callout, custom driver, injection, hooking, detour, game-memory access, protected-process operation, anti-cheat modification, system proxy change, DNS change, adapter reset, or default-route replacement. Games without a documented compatible endpoint/proxy configuration are `Unsupported`.

### Repository decisions

- New independent crate: `crates/network-path`, package name `radial-network-path`.
- No new async runtime. `std::net` nonblocking sockets, one event-driven worker per active direct relay, bounded queues, cancellation flags, and one worker per active simulation are sufficient. Tauri already owns its runtime; commands use bounded blocking workers.
- Existing Guard ETW remains the only per-process network-byte telemetry source. The new crate does not decode ETW, infer game endpoints, or duplicate process-rate sampling. Path probes measure only configured relay endpoints.
- Game launch records and arguments are not rewritten. Integration profiles are new data and are consulted only by Network Path commands.
- Network Path owns no Guard journal entries. Guard owns no Network Path routes. The existing launcher identity rule already prevents UDP throttling and all suspension of the in-process relay; no broad process-name exclusion is added.
- Baseline: `cdb91440df36c15341ff309abff4655b0c03c7fb`, which contains the verified icon head `dd83fe23...` after that branch was merged and deleted. `main`, the historical icon commits, and PRs #4/#5/#6 remain untouched.

## 2. Supported operating modes

| Mode | Application requirement | Peer requirement | Availability boundary |
|---|---|---|---|
| Direct Local UDP Relay | Application can be explicitly configured to send UDP to the relay and accept replies from it | Configured application/server endpoint | Live client function; no interception |
| SOCKS5 UDP | Application explicitly supports SOCKS5 UDP ASSOCIATE | RFC 1928 SOCKS5 server | Client function; never system-wide proxy configuration |
| Custom encapsulated tunnel | Application can use the local relay | Versioned authenticated peer | Loopback simulator only in this delivery |
| Single-best / duplication / adaptive | Same as custom tunnel | Peer implements setup, dedup, return path, and probes | Simulation only until a compatible remote peer and production handshake are enabled |
| Route-only | Application destination and authorized gateway/interface are known | Windows route support and elevation for mutation | Read-only by default; host-route mutation requires explicit confirmation |
| FEC | Not available | No complete negotiated send/recovery protocol | Interface only; disabled, never advertised as active |

Custom remote peer definitions are representable in configuration so an interoperable peer can be configured later. Activation rejects non-loopback custom peers with `RemoteModeDisabled`: the current pre-shared-key AEAD authenticates packets but does not provide the required authenticated remote enrollment/handshake, forward secrecy, or production server lifecycle. Encryption alone is not treated as production readiness.

## 3. Module boundaries and data flow

```text
Compatible application
        | explicitly configured UDP destination
        v
loopback LocalUdpRelay
        |
        +-- DirectTransport -> configured application server
        |
        +-- Socks5UdpAssociation -> explicitly configured SOCKS5 peer
        |
        +-- TunnelTransport (loopback in this delivery)
              | SequenceManager -> AEAD codec -> PathManager
              |                                  |
              |                                  +-> configured UDP paths
              v
        authenticated decode -> replay window/dedup -> correct local client

Tauri commands -> validated config + lifecycle owner + diagnostics
Windows IP Helper -> read-only adapters/routes; separately authorized route owner
Guard/ETW -> remains independent process telemetry; no packet or payload sharing
```

Principal modules:

- `config`, `capability`, `error`: validated persisted models, explicit integration capabilities, structured errors.
- `relay`: direct relay, session table, lifecycle, bounded queues, RFC 1928 client.
- `protocol`: fixed header, validation, destination codec, XChaCha20-Poly1305 AEAD and keyring.
- `multipath`: sequence/replay bitmap, path state, scheduler, EWMA/probe scoring, hysteresis, disabled FEC boundary.
- `simulation`: deterministic loopback authenticated peer and bounded loss/delay/duplication/reordering queues.
- `adapters`, `routes`: Windows read-only discovery and separately validated route mutation ownership.
- `telemetry`: small path/session counters only; no second ETW implementation.

## 4. Game capability and persistence

`network_path.json` has `schema_version = 1`, conservative limits, disabled global activation, per-game integration records, and relay profiles. A game record contains its `UniqueId`, normalized executable identity (identity only, never a launch command), integration type, loopback bind, configured destination, relay profile reference, network mode, path cap, and enabled state. Unsupported is the default. UDP use alone never changes that value.

Writes use the launcher's locked unique-temp + `fsync` + atomic replacement helper. Corrupt configurations are rejected and preserved rather than partially activated. Secrets live separately in `network_path_secrets.json` as current-user DPAPI `dpapi:v1:` values. The main configuration contains only secret references and a boolean configured indicator. Diagnostics never return key material or SOCKS passwords.

## 5. Local relay and sessions

The direct relay binds only `127.0.0.1` or `::1`; public/external bind is rejected in this delivery. Each local client gets an isolated upstream socket and session record. Replies are accepted only from the configured destination. Session setup rejects destination/listener loops, invalid ports, oversize datagrams, non-loopback clients, and capacity exhaustion.

The worker is event-driven with nonblocking sockets and a short sleep when idle. It has no per-datagram threads. Idle expiry, per-client token-bucket limits, global/session queue limits, backpressure counters, cancellation, and bounded join behavior are mandatory. Queue overflow drops new work and increments diagnostics; it never grows memory or blocks game launch/UI.

SOCKS5 implements method negotiation, optional RFC 1929 username/password authentication, UDP ASSOCIATE, IPv4/IPv6/domain address codecs, non-fragmented UDP encapsulation, exact relay-source validation, timeouts, and TCP/UDP cleanup. Fragmented SOCKS datagrams are rejected. Credentials are used only in memory after DPAPI decryption.

## 6. Wire protocol version 1

All integers are big-endian. The fixed plaintext header is 40 bytes:

| Offset | Field | Size |
|---:|---|---:|
| 0 | magic `RNP1` | 4 |
| 4 | version (=1) | 1 |
| 5 | message type | 1 |
| 6 | flags (currently zero) | 2 |
| 8 | random session ID | 8 |
| 16 | logical sequence number | 8 |
| 24 | path ID | 2 |
| 26 | key ID | 2 |
| 28 | Unix timestamp milliseconds | 8 |
| 36 | ciphertext payload length, including 16-byte tag | 4 |

Message types: Data=1, Probe=2, ProbeResponse=3, Heartbeat=4, SessionSetup=5, SessionTeardown=6, PathHealth=7. FECParity=8 is reserved and rejected. Destination metadata appears only in SessionSetup: address family, address length, address bytes/domain, and port. Data after setup carries only application payload.

The complete header is AEAD associated data. XChaCha20-Poly1305 uses a 32-byte key and a 24-byte nonce composed of direction (u32), session ID (u64), and logical sequence (u64). Duplicated paths retain the logical sequence; path ID is authenticated in the header. Decryption/authentication occurs before any replay-window insertion. Unknown keys, versions, flags, message types, lengths, oversized packets, invalid destinations, and unexpected source addresses are rejected.

A keyring holds at most a current and one previous key for bounded rotation. Session IDs come from OS randomness and exclude zero. Sessions expire. The independent replay structure handles u64 serial wraparound, but a live AEAD session is closed at sequence exhaustion rather than reusing a nonce; a new session/key is required. Production remote mode additionally requires an authenticated enrollment/handshake and is disabled.

## 7. Sequencing, paths, probing, scheduling

Each direction/session has a fixed bitmap replay window (default 1024, hard maximum 4096). It accepts first and in-window out-of-order packets, rejects exact duplicates and stale packets, advances on u64 serial arithmetic, and has constant memory. Session maps are capacity-limited and idle-pruned. Unauthenticated sequence numbers never allocate state.

Each configured path stores stable ID, local bind and peer endpoint, state, EWMA RTT/jitter, loss/success, last probe/data exchange, consecutive failures, cooldown, recovery confirmations, score, and scheduling state. Probe protocol responses—not ICMP reachability—are the only health proof. Probe rates and outstanding probes are bounded; stale measurements cannot make a path healthy.

The score is an estimated milliseconds cost rather than copied vendor coefficients:

```text
expected_loss_delay = rtt * loss_ratio / max(1 - loss_ratio, 0.01)
score_ms = rtt_ewma + jitter_ewma + expected_loss_delay
           + rtt_ewma * probe_failure_ratio
```

At least three samples are required. Failure cooldown and two successful recovery probes are required. Switching uses a configurable margin (default max(5 ms, 10% of current score)) to prevent flapping. If no healthy path exists, sending fails visibly; it does not fall back to an unvalidated endpoint.

SingleBest selects the lowest-score healthy path. ControlledDuplication selects at most the explicit path/byte cap (default maximum two). Adaptive starts single-best and permits bounded duplication only under measured impairment. FEC exposes a disabled strategy interface and no live mode.

## 8. Windows adapter and route safety

Read-only enumeration uses `GetAdaptersAddresses` and `GetIpForwardTable2`, with bounded adapter/address/route conversion, IPv4/IPv6 gateways, interface indexes/status, tunnel naming, and a signature that lets refreshes detect changes. This reuses the established API family but not Guard policy or its mutable tuning code.

Only individual host routes (`/32` or `/128`) are candidates. Preview includes destination, prefix, interface, next hop, metric, and exact conflicts. Default routes, unspecified/multicast destinations, invalid interfaces/next hops, and pre-existing identical routes not owned by Network Path are rejected. Apply requires an exact confirmation token and elevation when Windows demands it.

A route record is durably journaled before `CreateIpForwardEntry2`; failed creation leaves a pending record for diagnostics/recovery. Restore scans the IPv4/IPv6 forward tables for an exact field match and calls `DeleteIpForwardEntry2` only when the table row is `Protocol == MIB_IPPROTO_NETMGMT` and `Origin == NlroManual`; unrelated or foreign rows are ignored. A `RouteNotFound` result clears the absent owned record, while any other delete failure retains it for explicit recovery. No `SetIpForwardEntry2`, default-route change, Guard rollback integration, or deletion of unrelated routes exists. Stale records after restart are shown and restored only through the explicit Restore action. No administrator route test is run without separate approval.

## 9. Resource limits and failure behavior

| Resource | Default | Hard maximum |
|---|---:|---:|
| Concurrent local sessions | 64 | 128 |
| Configured paths/profile | 2 | 4 |
| Application UDP payload | 1200 bytes | 1400 bytes |
| Queued datagrams/engine | 256 | 1024 |
| Queued bytes/engine | 256 KiB | 1 MiB |
| Replay window/session | 1024 bits | 4096 bits |
| FEC group | 0 (disabled) | 0 in this delivery |
| Probe interval | 5000 ms | minimum 1000 ms |
| Probe timeout | 800 ms | maximum 5000 ms |
| Probe attempts | 1/interval/path | 4/second global |
| Retries | 1 | 2 |
| Client datagrams/second | 256 | 10,000 |
| Session idle timeout | 120 s | 5–3600 s |
| Peer impairment queue | 256 datagrams | fixed |
| Route journal records | 64 | 64 |
| Pending route previews | 16 | 16 |
| Adapter / address / gateway caps | 256 / 64 / 32 | same |
| Route table scan cap | 4096 | 4096 |

Peer loss, invalid configuration, authentication failure, queue pressure, or socket errors produce structured counters/errors. They never crash or hang the launcher, silently modify routing, switch to untrusted endpoints, or block game launching. Stop cancels simulation state and relay workers, closes sockets, clears sessions, and leaves unrelated networking untouched. Route restore is a separate explicit action: it only deletes journaled `RadialLauncher.NetworkPath` host routes and is never gated by the feature flag; a shutdown or crash never auto-deletes routes, so stale records after restart require that same explicit restore.

## 10. Threat model

Attackers include a local process sending to the loopback listener, an on-path injector, a malicious/misconfigured peer, replay/duplicate floods, malformed length/key/timestamp input, a hostile frontend invoking allowed commands, and stale route journals. Assets are game availability, launcher responsiveness, peer keys/passwords, routing integrity, bounded CPU/RAM, and Guard invariants.

Controls include loopback-only relay, exact configured destinations/sources, capacity checks before allocation, AEAD over metadata and payload, OS-random sessions, replay validation after authentication, constant bounded state, narrow Tauri ACL commands and confirmation tokens, DPAPI secret storage/redaction, host-route-only ownership, and remote custom transport disabled. A same-user local process may send traffic through a configured direct relay; this is why no public listener, arbitrary destination API, or open proxy is exposed. Compromise of the Windows user/DPAPI is out of scope.

## 11. Acceptance and validation plan

- Protocol golden round trips; every truncated header/body length; wrong magic/version/type/flags/key; tamper, replay, stale/out-of-order, wrap, key rotation, expiry, and source validation.
- Direct relay: one/multiple clients, response routing, idle cleanup, capacity, rate/queue bounds, loop rejection, cancellation, socket errors, concurrent shutdown.
- SOCKS5: no-auth and authenticated RFC negotiation, IPv4/IPv6/domain codec, association, malformed replies, fragmentation rejection, mock UDP echo, cleanup.
- Multipath: deterministic two-path RTT/loss/duplication/reordering/failure/recovery/restart, dedup before forwarding, single/limited/adaptive scheduling, no-healthy-path failure.
- Adapters/routes: pure validation/conflict/ownership/journal tests and read-only Windows smoke; no elevated mutation without approval.
- UI/ACL: exact command/capability/handler manifests, unavailable-live labeling, no simulation-as-live claim, settings round trip/redaction, existing Wheel/Cards/Guard regression tests.
- Performance: local release-mode microbenchmarks and end-to-end simulator measurements; report distributions and environment, separate from internet latency. No sub-millisecond or improvement claim without measurements.
- Final gates (2026-12-19, including the Lower the Ping! stabilization,
  independent concurrency audit, and cross-process transaction-safety pass):
  rustfmt, Clippy `-D warnings` (0 warnings), 535 workspace release tests
  (including deterministic thread tests and genuine separate-OS-process tests
  for the transaction lock), 16 JS test files (110 tests), line limits,
  generated CODEMAP, and full diff review. `cargo audit`/`cargo deny` and the
  production build (`build.ps1`, `dist/Setup.exe`) were last run in the
  preceding stabilization pass and not rerun in the cross-process pass.
  Elevated route mutation, interactive WebView2 desktop smoke, real game
  launch, and live relay/game traffic remain separately approved tests.

## 12. Delivered launcher integration

The implementation follows this design without altering game launch behavior.
The only launch integration is a non-blocking post-success helper hook
(described below); game targets/args/working-dir and `ShellExecuteW` behavior
stay unchanged:

- **Commands (13, all async with blocking work on `spawn_blocking`):**
  `network_path_status`, `network_path_capabilities`,
  `network_path_validate_profile`, `network_path_save_profile`,
  `network_path_set_secret`, `network_path_list_adapters`,
  `network_path_test_peer`, `network_path_route_preview`,
  `network_path_route_apply`, `network_path_route_restore`,
  `network_path_simulator_start`, `network_path_simulator_stop`, and
  `network_path_diagnostics`. `main.rs`, `command_manifest.rs`,
  `capabilities/default.json`, and `ui/hero_adapter.js` stay in exact sync.
- **UI (Lower the Ping! UX simplification):** the main Launcher view keeps
  the wheel/cards, details, Play/Fix Match, and one prominent accessible
  **Lower the Ping!** switch (`ui/modules/lower-ping.js`,
  `role="switch"`, `aria-checked`, native Enter/Space, visible focus,
  toggle sounds, honest Off/On/degraded status copy). The visible main-view
  note states the feature is experimental and currently runs only a safe local
  simulation and diagnostics; it does not route game traffic or guarantee
  lower ping, and no ping reduction has been demonstrated. All Guard and
  Network Path panels/tabs and technical opt-ins (`network_path_engine`,
  `GameGuardEnabled` notifications) live inside a collapsed-by-default
  **Advanced** dialog (`ui/modules/advanced.js`, `#advancedOverlay`) opened
  from the subtle Advanced button. The app remains usable without opening
  Advanced. `ui/modules/network-path-panel.js` still exposes the deterministic
  loopback simulator, read-only adapter snapshot, host-route
  preview/token/apply/restore, diagnostics, and explicit live-unavailable
  labels; recovery controls (`Stop simulation`, `Restore all owned routes`,
  `Stop Guard`) stay ungated inside Advanced.
- **Master switch persistence and side effects:** `settings.json` adds
  `LowerPingEnabled` (bool, default `false`; missing/legacy files load false;
  unknown keys preserved; `GameGuardEnabled` unchanged). IPC/UI expose
  camelCase `lowerPingEnabled`. Every cooperating process that reads or writes
  `settings.json` and `features.json` acquires
  `settings_tx::lock_settings_transaction()`: a Windows named mutex
  `Local\RadialLauncher.SettingsTx.<sha256(canonical lowercased data dir)>`
  (`CreateMutexW` + bounded `WaitForSingleObject` 10 s; `WAIT_ABANDONED`
  accepted and treated as acquired; RAII `ReleaseMutex`/`CloseHandle`; the OS
  releases it on process death so no stale lock file needs cleanup), then the
  in-process `SETTINGS_TRANSACTION_LOCK` mutex. Equivalent path forms (`..`,
  case, slashes) share one mutex; independent data directories are isolated.
  Lock order is cross-process named mutex → in-process transaction mutex →
  artwork configuration lock (credentials only) → `json_store` per-path mutex
  → `{path}.lock` sidecar, never reversed and never held across
  route/simulator/network/audio/UI work. Writes are field-scoped
  (`settings_fields.rs`): only named fields are inserted into the existing
  JSON object under `json_store::update_json_object` and read back for
  verification, so unrelated fields, unknown keys, and concurrent unrelated
  updates from other processes are never clobbered by stale snapshots. UI
  settings builders pass `changed: [fields]` to `set_launcher_settings`/
  `set_features` and merge only the returned fields into state. ON and OFF both
  go through one transactional backend command, `set_lower_ping_enabled`
  (`lower_ping_commands.rs`, synced in `main.rs`/`command_manifest.rs`/
  `capabilities/default.json`/`ui/hero_adapter.js`), because `settings.json`
  and `features.json` are separate stores. Turning ON reads authoritative
  settings/features, writes only `LowerPingEnabled: true`, verifies it, writes
  only `network_path_engine: true` (preserving unrelated settings and every
  other feature flag), verifies it, and returns authoritative state. If the
  second write fails, it rewrites and verifies only the previous
  `LowerPingEnabled` value and distinguishes rollback success from rollback
  failure; if the first write fails ambiguously, it re-reads settings and
  rolls back only `LowerPingEnabled` when the authoritative value changed.
  Turning OFF writes only `LowerPingEnabled: false`, verifies it, then stops
  the loopback simulator through the ungated sync stop helper; other feature
  flags and Guard state stay untouched, and owned routes are never
  auto-restored/deleted (remaining routes point to `Advanced → Network Path`
  for explicit restore). The UI updates displayed state only after backend
  confirmation; after any failure it re-reads authoritative settings/features,
  restores the prior display when rollback is confirmed, and shows a
  degraded/inconsistent state when recovery fails. It never applies/restores
  routes, writes profiles/secrets, changes Guard profile/state, or requests
  elevation. **Cross-file guarantee limit:** the two-file operation is a
  cross-process-serialized best-effort compensation, not one disk-atomic
  transaction. A process crash between the two files can leave
  `LowerPingEnabled=true` with `network_path_engine=false`; the UI treats ON
  as confirmed only when both flags are on, shows the degraded state, and OFF
  then ON recovers (a later ON also completes both fields under the lock).
  Non-cooperating external editors do not take the named mutex, though every
  per-file read-modify-write still holds the `json_store` sidecar lock. The
  UI single-instance mutex (`Local\RadialLauncherUiMutex`) is not relied on
  for transaction safety because it is gated by a feature flag, is not keyed
  by data directory, and does not cover early CLI flags or child/helper
  processes. `export_settings` and `import_settings` refuse paths targeting
  launcher data-store files.
- **Post-launch safe helpers (after successful game launch only):**
  `library_launch.rs` preserves trusted-record resolution and `ShellExecuteW`
  exactly and calls `spawn_post_launch_helpers(resolved_exe)` only after
  success. The detached thread returns immediately when both settings are off.
  Otherwise `LaunchAutoRunPlan` runs two independent helpers: (1) Guard
  `Request::GameStarted` only when `game_guard_enabled` is true (once, with
  profile from `load_guard_profile_sync()` — default `balanced` — and
  basename-only `.exe` exe-hint, empty hint skipped); `lower_ping_enabled`
  never enables or notifies Guard; (2) when `lower_ping_enabled` is true,
  auto-start the deterministic loopback reference simulation with fixed seed
  `1` / `SchedulingPolicy::SingleBest` through the same gated validation as
  `network_path_simulator_start` (requires `network_path_engine`; if off/error
  it is skipped and logged), without touching Guard state. Neither helper's
  error prevents the other. Failures are non-secret `eprintln!` lines and
  never block or fail the launch. No routes are previewed/applied/restored; no
  profile/secret/route journal, adapter, DNS/firewall/default-route,
  elevation, or game process handle is touched. There is no game-exit hook, so
  the simulation remains active until toggled off, stopped in Advanced, or the
  launcher restarts.
- **Persistence:** `network_path.json` (schema v1) stores validated engine
  configuration; `network_path_secrets.json` stores current-user DPAPI
  `dpapi:v1:` secrets; `network_path_routes.json` stores the fsynced route
  journal. Writes go through `json_store::update_json_object`/`write_atomic`
  and preserve unrelated keys or corrupt files. `settings.json`/`features.json`
  writes go through field-scoped helpers (`settings_fields.rs`) that insert
  only the changed fields, reload, and verify, and share the cross-process
  named mutex + in-process `settings_tx` transaction mutex with every other
  cooperating writer.
- **Feature flag:** `network_path_engine` is opt-in (`false` by default) and
  gates profile/secret writes, route apply, and simulator start (including
  post-launch auto-start). Status, capabilities, adapter discovery,
  diagnostics, simulator stop, and route restore stay available when it is
  off. Technical opt-ins are editable only inside Advanced, not Settings.
- **Boundary:** no game is launched, modified, injected, captured, or
  re-prioritized. Guard policy/journal state is never touched by the master
  switch. Custom remote peer activation returns `RemoteModeDisabled`;
  direct/SOCKS5 relay primitives are crate-level and tested, not wired into
  game launch. Loopback simulation is not live traffic interception and makes
  no guaranteed ping-reduction claim; the automatic post-launch run is a
  clearly labeled local reference/test simulation, not game-traffic
  acceleration.
- **Verification:** 56 crate unit tests plus 2 relay integration tests,
  focused JS contract tests (including `tools/test-lower-ping.mjs` and
  strengthened Guard/Network Path tests), release benchmarks, and the full
  workspace gates. Measured results and remaining limits are in
  `NETWORK_PATH_ENGINE_REPORT.md`.
