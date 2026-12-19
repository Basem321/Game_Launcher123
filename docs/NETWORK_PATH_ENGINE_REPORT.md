# Network Path Engine — Verification Report

Status: implemented on `feature/user-mode-network-path-engine` (baseline `cdb9144`).
Design: [`NETWORK_PATH_ENGINE_DESIGN.md`](NETWORK_PATH_ENGINE_DESIGN.md).
Date: 2026-12-19.

This report records what was implemented, the engineering/security passes, the
measured performance, the final gates, and the remaining limits. It makes no
claim of transparent interception, packet capture, internet-latency improvement,
or anti-cheat compatibility.

## 1. Delivered scope

| Area | Delivered |
|---|---|
| New crate | `crates/network-path` (`radial-network-path`), independent of Guard policy and Windows-free at the protocol/simulation layer |
| Direct relay | Loopback-only UDP relay, isolated upstream socket per client, bounded sessions/queues, rate limits, idle expiry, cancellation |
| SOCKS5 UDP | RFC 1928 method negotiation, optional RFC 1929 authentication, UDP ASSOCIATE, IPv4/IPv6/domain codecs, fragment rejection, source validation |
| Wire protocol | 40-byte big-endian `RNP1` v1 header, XChaCha20-Poly1305, two-key rotation, replay bitmap, timestamp/type/length validation |
| Multipath | Sequencing, dedup, path metrics/probes/scoring/hysteresis, single-best/limited-duplication/adaptive scheduling, disabled FEC boundary |
| Simulation | Deterministic loopback peer, loss/delay/duplication/reordering queues, reference scenario used by UI and benchmarks |
| Windows discovery | Read-only IP Helper adapter and route enumeration, bounded conversion, stable change signature |
| Route owner | Host-route `/32` or `/128` preview, confirmation token, elevation check, fsynced journal before mutation, exact-match restore |
| Launcher IPC | 13 validated Tauri commands with exact `APP_COMMANDS`/capability/JS allowlist sync |
| UI | Third `Network` top-level tab: feature state, loopback simulator, read-only adapters, route preview/apply/restore, diagnostics, explicit live-unavailable labels |
| Feature flag | `network_path_engine`, opt-in and default `false`; stop, restore, status, adapters and diagnostics remain available when off |
| Persistence | `network_path.json`, `network_path_secrets.json` (DPAPI), `network_path_routes.json`; existing file schemas unchanged |

Custom remote peer definitions can be represented, but activation is rejected
with `RemoteModeDisabled`. The launcher exposes the deterministic simulator and
the route-only owner; it does not launch or rewrite games to use a relay. Direct
and SOCKS5 primitives are crate-level and covered by unit/integration tests, not
by an automatic game-launch integration.

## 2. Engineering and review passes

1. **Feasibility / boundary pass** — established what user mode can do without
   interception. Rejected WinDivert, Wintun, TAP, Npcap/pcap, WFP callouts,
   drivers, injection, hooking, detours, game-memory access, anti-cheat
   changes, DNS/firewall/system-proxy changes, adapter resets, and default-route
   replacement. Recorded in the design document.
2. **Protocol / relay / resource pass** — reviewed AEAD-before-replay ordering,
   bounded header/destination parsing, session and queue caps, token buckets,
   cancellation/join behavior, and simulation determinism. Added/kept tests for
   truncation, tamper, replay/wrap, key rotation, SOCKS malformed replies,
   fragmentation, queue pressure, capacity, and shutdown.
3. **Integration / security pass** — verified loopback-only binds, exact command
   ACLs, DPAPI secret separation, no secret logging, feature gating, route
   journal-before-mutation, elevation requirement, exact ownership matching on
   restore, and `RemoteModeDisabled`. Guard remains independent; no game process
   is opened, suspended, throttled, or re-prioritized.
4. **Performance / UI pass** — added release-mode benchmarks and re-checked the
   UI contract: simulation-only/live-unavailable labels, disabled-state copy,
   preview token, elevation warning, and ungated Stop/Restore. Added a focused
   JS contract test.
5. **Final gate pass** — fmt, Clippy `-D warnings`, workspace release tests, JS
   tests, line limits, dependency audit/deny, production build and installer.

### Findings fixed during review

- Added missing `is_empty()` methods to `ReplaySessions` and `ProbeBook`
  (`clippy::len_without_is_empty`).
- Renamed `SequenceManager::next` to `next_sequence` to avoid confusion with
  `Iterator::next`; updated simulation call sites.
- Simplified an `Option` guard in the simulation peer with `?`.
- Fixed the benchmark's in-memory route store to actually persist the journal
  between operations (benchmark-only defect; product journal uses the real
  fsynced file store).
- Fixed the Network panel so refreshes do not recreate the controls and discard
  in-progress input; the panel now checks a real `netpathControls` container.

No product security defect was found in the final review. Remaining limits are
listed in section 7.

## 3. Security boundary

- Relay binds only `127.0.0.1`/`::1`; public/external bind is rejected.
- No packet interception, capture driver, kernel component, injection, hooking,
  detour, or anti-cheat modification exists in the crate or launcher integration.
- The custom remote tunnel is loopback-only in this delivery; non-loopback
  activation is rejected with `RemoteModeDisabled` because authenticated remote
  enrollment/handshake and production server lifecycle are not implemented.
- Route mutation is limited to an individual `/32` or `/128` host route. Preview
  is read-only; apply requires the exact short-lived confirmation token and
  administrator elevation. The journal is fsynced before `CreateIpForwardEntry2`.
  Restore only deletes an exact table match whose `Protocol` is
  `MIB_IPPROTO_NETMGMT` and `Origin` is `NlroManual`; unrelated routes are never
  deleted. `RouteNotFound` clears the absent owned record; other failures retain
  it for explicit recovery. Default routes, DNS, firewall, adapters, and game
  priority/affinity are untouched.
- SOCKS5 credentials live in a separate `network_path_secrets.json` as
  current-user DPAPI `dpapi:v1:` values. Configuration contains only a secret
  reference and a configured boolean. Diagnostics return labels/booleans, never
  passwords or keys.
- Tauri commands are async and run blocking work through `spawn_blocking`.
  `command_manifest_tests` enforce exact handler/ACL/JS allowlist agreement.
- Feature gating: profile save, secret write, route apply, and simulator start
  require `network_path_engine`. Stop, route restore, status, capabilities,
  adapters, diagnostics, and peer simulation tests remain readable/usable so the
  user can recover and inspect while the feature is off.
- Guard and Network Path journals are separate; Network Path never touches Guard
  policy or game launch records.

## 4. Resource and concurrency review

| Resource | Default | Hard maximum |
|---|---:|---:|
| Concurrent local relay sessions | 64 | 128 |
| Paths per relay profile | 2 | 4 |
| Application UDP payload | 1200 bytes | 1400 bytes |
| Queued datagrams / bytes | 256 / 256 KiB | 1024 / 1 MiB |
| Replay window | 1024 bits | 4096 bits |
| Probe interval / timeout | 5000 / 800 ms | min 1000 / max 5000 ms |
| Session idle timeout | 120 s | configurable bounded range |
| Route journal records | 64 | 64 |
| Pending route previews | 16 | 16 |
| Adapter / address / gateway caps | 256 / 64 / 32 | same |
| Route table scan cap | 4096 | 4096 |

The direct relay uses one event-driven worker with nonblocking sockets and a 1 ms
idle tick; it does not create a thread per datagram. Queue overflow drops new
work and increments counters instead of growing memory. Replay state is
constant-size per session and is allocated only after authentication. Route
preview/apply/restore is serialized by the launcher runtime mutex. No Tokio or
new async runtime was added.

Relevant tests include relay multi-client routing and rate limiting, session
capacity/expiry, queue bounds, SOCKS5 negotiation/authentication/malformed
replies/fragmentation, replay duplicate/stale/wrap behavior, key rotation,
tamper/truncation, simulation loss/reordering/failure/recovery, journal
corruption/restore failures, and concurrent store writes.

## 5. Measured performance

Environment:

- AMD Ryzen 5 7535HS, 6 cores / 12 logical processors, 3.3 GHz
- Windows 11 Home Single Language, 10.0.26300, x64, 7.6 GB visible RAM
- `rustc 1.100.0` / `cargo 1.100.0` (x86_64-pc-windows-msvc), Node 22.19.0
- Release profile, `CARGO_BUILD_JOBS=1`, local loopback only

Command: `cargo run -p radial-network-path --release --example benchmarks`

| Benchmark | n | mean | p50 | p95 | p99 |
|---|---:|---:|---:|---:|---:|
| Protocol seal, 1200 B payload | 20,000 | 6.79 µs/op | 6.4 | 8.3 | 9.7 |
| Protocol open, 1200 B payload | 20,000 | 6.56 µs/op | 6.3 | 7.6 | 8.8 |
| Replay window, sequential (1000-op batches) | 200 batches | 0.0271 µs/op | 0.0258 | 0.0435 | 0.0468 |
| Simulation, single-best | 120 runs | 113.95 µs/scenario | 107.3 | 151.8 | 165.6 |
| Simulation, controlled duplication | 120 runs | 129.45 µs/scenario | 113.9 | 178.2 | 238.9 |
| Simulation, adaptive | 120 runs | 107.71 µs/scenario | 100.8 | 136.0 | 164.0 |
| Direct relay, loopback RTT, 256 B | 300 | 3095.75 µs/roundtrip | 3119.9 | 3234.2 | 3293.5 |
| Route preview/apply/restore, in-memory backend | 2,000 | 2.72 µs/cycle | 2.5 | 4.4 | 5.9 |
| Read-only adapter enumeration | 60 | 4233.03 µs/call | 3999.0 | 5390.5 | 5646.5 |

Notes:

- Protocol timing includes allocation and full validation; 1256-byte wire size
  for a 1200-byte payload.
- The simulation is deterministic: the benchmark verifies identical summaries
  for repeated seed 42. Single-best/adaptive selected path 1; controlled
  duplication selected paths 1 and 2 in the reference scenario.
- The loopback relay RTT is dominated by the worker's 1 ms idle tick (and the
  echo thread), not by a WAN path. It is not an internet-latency measurement.
- The adapter number reflects this machine (8 adapters, 1 tunnel-like). Values
  vary by hardware and loaded services.
- No sub-millisecond or real-game improvement claim is made.

## 6. Final gates

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | pass (exit 0) |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass (exit 0, 0 warnings) |
| `cargo test --workspace --release` | pass: **486 passed, 0 failed** |
| `radial-network-path` tests | 56 unit + 2 integration pass |
| JS tests (`node --test tools/test-*.mjs`) | all 15 files pass, including the new Network Path contract test |
| `tools/check-line-limits.ps1` | pass (all Rust/non-vendored JS ≤ 299 lines) |
| `cargo audit` | 0 vulnerabilities; 1 allowed unmaintained warning (`chrono`, no fixed upgrade), exit 0 |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok (existing duplicate-version warnings only) |
| `build.ps1` | release build succeeded; staged `launcher-ui.exe`, `guard-service.exe`, `guard-cli.exe`, `guard-agent.exe`; `dist/Setup.exe` = 8.15 MB with Inno Setup 6 |

Not run in this delivery (require separate approval): elevated OS route
creation/deletion, live game traffic through a relay, live SOCKS5 activation,
anti-cheat-protected games, and any internet path-quality comparison.

## 7. Remaining limits and follow-ups

- Remote custom peers and live multipath remain unavailable by design until an
  authenticated enrollment/handshake and production peer lifecycle exist.
- FEC is an interface boundary only; it is disabled and never advertised active.
- The launcher UI does not yet provide a full profile/secret editor; the
  validated save/validate/secret commands and file schema are present for a
  follow-up UI or external tooling.
- Direct/SOCKS5 relay activation is not wired into game launch; games are not
  modified. Only explicit simulation and route-only ownership are exposed.
- Route mutation has mock/unit coverage and a read-only Windows smoke test; the
  elevated mutation path still needs an approved isolated Windows E2E run.
- Same-user local processes can send traffic to a configured loopback relay;
  therefore the listener is loopback-only and there is no arbitrary destination
  API or open proxy. Windows user/DPAPI compromise is out of scope.
- No installer signing or auto-update was added.
