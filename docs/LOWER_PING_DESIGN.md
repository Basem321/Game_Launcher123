# Lower the Ping! — Design

Status labels used below: **BUILT** (code exists and compiles), **AUTO-TESTED**
(covered by automated tests), **LIVE-PENDING** (requires an owner-run live
check), **BLOCKED-OWNER** (needs an owner-provided asset/account/approval).

> No ping improvement is claimed until `lower_ping_results.json` contains
> owner-run measurements.

## Scope and non-goals

Lower the Ping! is an optional, opt-in experiment. It never installs a kernel
driver, WinDivert, or WFP callouts; never injects DLLs; never reads game memory;
never changes default routes, DNS, or firewall rules; never opens handles on
game or anti-cheat processes; and never kills processes. All steering is IPv4
UDP only and fails open to direct routing.

## Components

| Crate / module | Role | Status |
|---|---|---|
| `crates/network-path` (`radial-network-path`) | Local UDP relay, SOCKS5 UDP ASSOCIATE client, RNP1 protocol, multipath scheduler/simulation, read-only Windows adapters, journaled host-route ownership | BUILT / AUTO-TESTED |
| `crates/relay` (`radial-relay`) | Standalone authenticated relay server (tokio only here): X25519 handshake, allowlist, destination policy, rate/session limits, CLI `keygen/add-client/link/check/serve`, systemd/Docker assets | BUILT / AUTO-TESTED |
| `crates/steering` (`radial-steering`, bin `lower-ping-helper`) | Wintun-based IPv4 UDP steering engine: IPv4/UDP parser, stateful NAT, per-destination relay transport, fail-open engine, Authenticode-checked Wintun loading, SDDL named pipe, journaled `/32` routes | BUILT / AUTO-TESTED (loopback E2E) |
| `crates/launcher-ui` | Settings/features flags, remote link import/confirm, DPAPI client identity, direct-vs-relay measurement, per-game anti-cheat consent, steering helper orchestration, UI states/panels, CLI `--lower-ping-ab` | BUILT / AUTO-TESTED |

## RNP1 protocol and relay

- Fixed 40-byte plaintext header: magic `RNP1`, version 1, message type, flags,
  random 8-byte session id, u64 logical sequence, path id, key id, Unix ms
  timestamp, ciphertext length. The whole header is AEAD associated data.
- XChaCha20-Poly1305 payload; nonce = direction (u32) || session id (u64) ||
  logical sequence (u64). Replay window (default 1024 bits, max 4096) is
  updated only after successful authentication. Message types: Data, Probe,
  ProbeResponse, Heartbeat, SessionSetup, SessionTeardown, PathHealth; FEC is
  reserved and rejected.
- Remote relay handshake: X25519 static keys, HKDF-SHA256 session keys,
  fingerprint pinning. Links use `radial-relay://KEY@host:port`. The relay
  authenticates clients against an allowlist (`authorized_clients.toml`),
  enforces destination policy and per-client/global rate and session limits,
  and echoes PROBE packets for RTT probes.
- Client remote mode is gated by `lower_ping_remote` (default false) plus
  `network_path_engine` and `LowerPingEnabled`. Peers live in
  `lower_ping_remote.json`; the client secret is stored DPAPI-protected in
  `lower_ping_client_secret.json`. Owner-run measurements are appended to
  `lower_ping_results.json`.
- **Crypto review gate:** the RNP1 handshake/key schedule is hand-written and
  covered only by automated tests. Automated tests prove it works, not that it
  is secure. Do not expose `radial-relay` to the internet before a recorded
  human cryptographic review or replacing the handshake with a reviewed
  library (e.g. Noise).

## Steering helper (Wintun)

- Opt-in `lower_ping_steering` (default false) plus a confirmed peer, per-game
  anti-cheat consent, the helper + signed `wintun.dll` staged next to the
  launcher, and a running `RadialGuard` service. Guard is the designed source
  of game UDP endpoints, so `lower_ping_steering_start` refuses to start when
  the service is not running (read-only probe in `guard_probe.rs`; the UI shows
  **Needs Guard**, never Active). The command validates every opt-in and
  launches the elevated helper via `ShellExecuteW("runas")` with
  `--launcher-pid`.
- Helper pipeline: read IPv4 UDP packets from Wintun → `NatTable` mapping →
  `RelayTransport` (one `RemoteClient` per destination) → relay → responses
  translated back through NAT and written to the adapter. Non-UDP and IPv6
  packets are left out of scope. Any relay/device failure fails open: the
  helper clears state and removes its `/32` routes so traffic returns to the
  normal path.
- `wintun.dll` is downloaded at build time from the pinned Wintun 0.14.1
  archive, SHA-256 `07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51`
  (verified against the official `https://www.wintun.net/builds/wintun-0.14.1.zip`
  download, 750540 bytes; `build.ps1` throws on mismatch), and
  Authenticode-verified by `build.ps1` and at load time.
- Routes are individual `/32` host routes (metric 5) on the helper adapter,
  journaled (fsynced) before apply and restored on helper startup, on game exit
  (`lower_ping_steering_watch.rs` polls the launched `.exe` by name with a
  Toolhelp snapshot — no process handles — and sends `stop`), on Stop, on helper
  crash (journal recovery at next start), and on launcher exit (the helper
  watches `--launcher-pid` with a Toolhelp snapshot and restores routes before
  exiting). `stop` restores routes and exits the helper; the next start
  elevates again. A crashed helper never auto-deletes unrelated routes.
  Recovery (`lower_ping_steering_stop`) is never feature-gated.
- Helper pipe `\\.\pipe\RadialLowerPingHelper` uses an explicit SDDL; commands
  are `status`, `start`, `stop`, `shutdown`.

## Guard coexistence and anti-cheat

- Guard's adaptive exclusions treat `lower-ping-helper` and `radial-relay` as
  tunnel owners (added to `assets/data/tunnel_processes.json` and
  `TUNNEL_OWNER_PREFIXES`), so Guard never suspends/throttles them; the helper
  never touches the game process.
- `assets/data/anti_cheat_registry.json` lists anti-cheat providers and
  markers; `radial-core::guard::anti_cheat` and `anti_cheat_consent` implement
  the read-only policy. Lower Ping steering/remote activation for a game with
  a detected provider requires explicit per-game consent (acknowledging every
  detected provider) stored in `lower_ping_remote.json`; a corrupt consent
  store fails closed for detected games.

## UI states and honest copy

Main view keeps the wheel, cards, details, Play, and one accessible
`Lower the Ping!` switch. The relay/steering UI lives in the collapsed
**Advanced** dialog. States: Off, Needs relay setup, Needs Guard, Ready, Active,
Degraded, Blocked by anti-cheat policy. **Needs Guard** is shown whenever
steering is enabled and the `RadialGuard` service is not running; Active is
never shown for steering without Guard. The visible note states that steering is
experimental, IPv4 UDP only, runs in a separate elevated helper, fails open,
and does not guarantee lower ping. Status copy never claims a ping improvement
without owner-run records in `lower_ping_results.json`.

## Measurement

- `lower_ping_remote_measure` / `launcher-ui.exe --lower-ping-ab <host:port>`
  sends UDP echo probes directly and through the relay and records a report in
  `lower_ping_results.json`. `scripts/user/lower-ping-ab.ps1` wraps it.
- `scripts/user/game-session.ps1` emits a JSON game-session record with
  `status=LIVE-PENDING`, `gameplayMemory=LIVE-PENDING`, `pingAbStatus=LIVE-PENDING`.
- `scripts/elevated/verify-steering.ps1` checks the helper/Wintun presence and
  adapter/routes after an approved elevated run.
- Loopback simulation/benchmarks prove the engine works; they are not
  internet-latency or real-game measurements.

## Resource limits and failure behavior

- Loopback relay binds only `127.0.0.1`/`::1`; sessions ≤ 128, queues ≤ 1024
  datagrams / 1 MiB, replay window ≤ 4096 bits, probes bounded, session idle
  timeout 5–3600 s, route journal ≤ 64 records. Queue overflow drops new work
  and increments diagnostics; it never blocks launch or the UI.
- Remote relay runs on the owner's host (VPS or container); the repository
  ships no live relay URL or key.

## Honest limits

- LIVE-PENDING: real internet relay measurements, real game traffic through
  Wintun steering, anti-cheat-protected games, elevated route verification.
- BLOCKED-OWNER: hosting a relay server, generating relay keys/links, and
  running the A/B measurement that populates `lower_ping_results.json`, plus a
  human cryptographic review of the hand-written RNP1 handshake before any
  internet-facing relay deployment.
- No kernel driver, WinDivert, WFP, or game-process interaction exists or is
  planned.
