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
| UI | Main Launcher view has one prominent accessible **Lower the Ping!** master switch; all Guard/Network Path panels and technical opt-ins live in a collapsed-by-default **Advanced** dialog; explicit live-unavailable labels and ungated recovery controls preserved |
| Feature flag | `network_path_engine`, opt-in and default `false`; stop, restore, status, adapters and diagnostics remain available when off; technical opt-ins editable in Advanced, not Settings |
| Post-launch helpers | After a successful launch only: Guard `GameStarted` notification only when `game_guard_enabled` is on; independently, deterministic loopback reference simulation (seed 1, SingleBest) when `lower_ping_enabled` and `network_path_engine` is on; detached, non-secret failure logging, never blocks/fails launch |
| Persistence | `network_path.json`, `network_path_secrets.json` (DPAPI), `network_path_routes.json`; `settings.json` adds `LowerPingEnabled` bool (default false) with unknown keys and `GameGuardEnabled` preserved; settings/features writes are field-scoped and serialized by a shared transaction mutex; existing file schemas unchanged |

Custom remote peer definitions can be represented, but activation is rejected
with `RemoteModeDisabled`. The launcher exposes the deterministic simulator and
the route-only owner; it does not launch or rewrite games to use a relay. Direct
and SOCKS5 primitives are crate-level and covered by unit/integration tests, not
by an automatic live game-traffic integration. The only automatic launch-time
action is the post-success safe-helper hook described in sections 1 and 8.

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

### 4.1 Settings/features concurrency (independent audits + cross-process pass)

All cooperating processes that read or write `settings.json` and
`features.json` are serialized by `settings_tx::lock_settings_transaction()`
for the whole read-modify-write or two-file transaction, not just one store.
The lock is a Windows named mutex
`Local\RadialLauncher.SettingsTx.<sha256(canonical lowercased data dir)>`
(`CreateMutexW`, bounded `WaitForSingleObject` 10 s, `WAIT_ABANDONED`
accepted, RAII `ReleaseMutex`/`CloseHandle`; the OS releases it when a process
terminates, so there is no stale lock file), acquired before the in-process
`SETTINGS_TRANSACTION_LOCK` mutex. Equivalent path forms resolve to the same
canonical directory and therefore the same mutex; independent data directories
use distinct mutexes.

| Writer | Store / field | Cross-process lock | In-process lock | Per-file protection |
|---|---|---|---|---|
| `set_launcher_settings` (`settings_commands.rs`) | `settings.json` all UI fields incl. `LowerPingEnabled`, `GameGuardEnabled`, `displayMode`, volumes, proxy URL | named mutex (canonical data dir) | `SETTINGS_TRANSACTION_LOCK` | `save_fields` (changed fields only, `update_json_object` read-modify-write, reload + verify) or `save_all`; path mutex + `{path}.lock` sidecar |
| `set_lower_ping_enabled` (`lower_ping_commands.rs`) | `settings.json` `LowerPingEnabled` + `features.json` `network_path_engine` | same named mutex held across both files | same mutex across both files | `save_lower_ping_enabled` and `save_network_path_engine` (single field each, reload + verify) |
| `set_media_credentials` → `set_media_credentials_sync` (`media_resolve.rs`) | `settings.json` DPAPI credential keys | same named mutex | same mutex, then artwork configuration lock | `update_json_object` (credential keys only), fail-record invalidation, legacy `keys.json` cleanup |
| `set_features` (`settings_commands.rs`) | `features.json` opt-in flags, `global_hotkey` | named mutex (canonical data dir) | `SETTINGS_TRANSACTION_LOCK` | `save_fields_to` (changed fields only; core flags locked true; reload + verify) or `save_all_to`; path mutex + sidecar |
| `get_launcher_settings` / `get_features` (`settings_commands.rs`) | readers | named mutex | `SETTINGS_TRANSACTION_LOCK` | atomic read under the same boundary (no torn cross-file snapshot) |
| `export_settings` / `import_settings` (`p8_features.rs`) | user-chosen export/import file | not the data store | none | refuses paths resolving to reserved launcher data files in the data dir |
| Tests only | `save`/`save_to` helpers (`#[cfg(test)]`), fault-injection stores, cross-process child worker | same lock where relevant | same mutex | same field-scoped/JSON-store paths |

Lock ordering: cross-process named mutex → in-process transaction mutex →
artwork configuration lock (credentials only) → `json_store` per-path mutex →
`{path}.lock` sidecar. No code acquires a later lock before an earlier one, no
code acquires the transaction lock recursively or while holding a `json_store`
or artwork lock, and no lock is held across route operations, simulator
start/stop, network I/O, or UI calls (the Lower Ping! transaction releases the
lock before returning to the async runtime; `audio::apply_settings_mix` runs
after the settings lock is released).

Rollback guarantees: Lower Ping! ON writes only `LowerPingEnabled` (and
verifies), then only `network_path_engine` (and verifies). On second-write
failure rollback rewrites and verifies only `LowerPingEnabled`; because
persistence is field-scoped, unrelated fields and concurrent unrelated updates
made by other processes cannot be overwritten by rollback. A first-write
failure is re-read from the authoritative store; only if the value changed is
that one field rolled back. If rollback or verification fails, the error says
the saved state may be inconsistent and a reload is required; the UI shows
degraded and OFF then ON recovers.

Limits (documented, not hidden): the two-file operation is a
cross-process-serialized best-effort compensation, not one disk-atomic
transaction. A process crash between the two writes can leave
`LowerPingEnabled=true` with `network_path_engine=false`; this is detected as
degraded on load/UI (ON is shown only when both flags are on) and recovered by
OFF then ON (or a later ON, which completes both fields under the lock)
without data loss. Non-cooperating external editors do not take the named
mutex, though every per-file read-modify-write still holds the `json_store`
sidecar lock and atomic replace, so interleaved field updates by cooperating
JSON-store writers are not torn. The `Local\` mutex namespace is scoped to
the current logon session (where all cooperating launcher processes for one
user profile run); the UI single-instance mutex (`Local\RadialLauncherUiMutex`)
is not relied on for transaction safety because it is feature-gated, not
data-directory-keyed, and skipped by early CLI flags/helper processes. Genuine
separate-OS-process tests are described in section 10.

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
| `cargo test --workspace --release` | pass: **535 passed, 0 failed, 0 ignored** (including the truth-table/independence post-launch helper tests, transactional Lower the Ping! fault-injection/file-restart/corruption tests, 10 deterministic in-process thread tests, and 10 cross-process tests = Tests A–I plus the child-worker harness entry; see section 10) |
| `radial-network-path` tests | 56 unit + 2 integration pass |
| JS tests (`node --test tools/test-*.mjs`) | all 16 files / 110 tests pass, including `test-lower-ping.mjs` transaction/reconciliation/changed-field/cross-process-lock contracts and strengthened Guard/Network Path safety tests |
| `tools/check-line-limits.ps1` | pass (all Rust/non-vendored JS ≤ 299 lines) |
| `cargo audit` | 0 vulnerabilities; 1 allowed unmaintained warning (`chrono`, no fixed upgrade), exit 0 (last run in the preceding stabilization pass; not rerun in the cross-process pass — no dependency changes) |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok (existing duplicate-version warnings only) (last run in the preceding stabilization pass; not rerun in the cross-process pass) |
| `build.ps1` | release build succeeded; staged `launcher-ui.exe`, `guard-service.exe`, `guard-cli.exe`, `guard-agent.exe`; `dist/Setup.exe` = 8.16 MB with Inno Setup 6 (last run in the preceding stabilization pass; not rerun in the cross-process pass) |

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
- The post-launch helper never applies/restores routes, writes profiles or
  secrets, changes adapters/DNS/firewall/default routes, requests elevation,
  or alters game priority/affinity; it only sends Guard `GameStarted` when
  `game_guard_enabled` is on and, independently, auto-starts the deterministic
  loopback reference simulation when `lower_ping_enabled` and
  `network_path_engine` are on. There is no game-exit hook: simulation remains
  active until the master switch is turned off, stopped in Advanced, or the
  launcher restarts.
- The automatic post-launch simulation is a local reference/test capability:
  it does not receive or route game traffic, does not establish any ping
  reduction, and must not be presented as acceleration. The UI note and status
  copy state this explicitly.
- Route mutation has mock/unit coverage and a read-only Windows smoke test; the
  elevated mutation path still needs an approved isolated Windows E2E run.
- Same-user local processes can send traffic to a configured loopback relay;
  therefore the listener is loopback-only and there is no arbitrary destination
  API or open proxy. Windows user/DPAPI compromise is out of scope.
- No installer signing or auto-update was added.

## 8. Lower the Ping! UX simplification and stabilization (2026-12-19)

- **One main-view switch:** `crates/launcher-ui/ui/index.html` places
  `#lowerPingRow` in the Launcher view with `#lowerPingToggle`
  (`role="switch"`, `aria-checked`, `aria-labelledby`, `aria-describedby`,
  native Enter/Space, focus-visible styling). `ui/modules/lower-ping.js`
  renders honest Off/On/degraded status copy and plays `toggle_on`/`toggle_off`
  only after confirmed success or `notification_error` on failure. The visible
  note states: experimental network feature; currently runs a safe local
  simulation and diagnostics; does not yet route game traffic or guarantee
  lower ping; no drivers or packet interception. No ping reduction has been
  demonstrated.
- **Advanced containment:** `#advancedOverlay` is a collapsed-by-default
  (`display:none`) modal dialog behind the subtle `Advanced` button. It holds
  Guard/Network Path tabs and panels, technical opt-ins
  (`network_path_engine`, `GameGuardEnabled` notifications), boundaries copy,
  and recovery controls. `ui/modules/advanced.js` handles focus trap, Escape,
  backdrop close, and return focus; `app.js` ignores global shortcuts while it
  is open. Settings no longer exposes `optGuard` or `network_path_engine` but
  still saves all existing fields/flags and tolerates their absence.
- **Transaction-safe switch behavior:** both ON and OFF call the single
  backend command `set_lower_ping_enabled` (`lower_ping_commands.rs`, wired in
  `main.rs`, `command_manifest.rs`, `capabilities/default.json`, and
  `ui/hero_adapter.js`). The command holds the shared
  `settings_tx::lock_settings_transaction()` (cross-process named mutex keyed
  by canonical data dir, then in-process mutex) across both stores. ON loads
  authoritative state, writes only `LowerPingEnabled=true` (field-scoped
  read-modify-write), verifies, writes only `network_path_engine=true`
  preserving other flags and unknown keys, verifies, and returns authoritative
  settings/features. If the second write fails, it rewrites and verifies only
  the previous `LowerPingEnabled` value, distinguishing rollback success from
  rollback failure (both errors reported); an ambiguous first-write failure
  re-reads settings and rolls back only that field when the authoritative value
  changed. OFF writes only `LowerPingEnabled=false`, verifies, then stops the
  loopback simulator via the ungated sync stop helper; feature flags, Guard
  state, and owned routes are untouched. Repeated requests are serialized by
  the shared cross-process + in-process transaction mutex and the UI busy
  flag. The frontend
  updates displayed state only after backend confirmation, re-reads
  `get_launcher_settings`/`get_features` after any failure, restores the
  previous display when rollback is confirmed, and shows an explicit
  degraded/inconsistent state (and notice) when rollback or recovery fails. It
  never calls route/profile/secret/Guard commands or elevation.
- **Independent post-launch auto-run:** `library_launch.rs` calls
  `launch_helpers::spawn_post_launch_helpers(resolved_exe)` only after
  `ShellExecuteW` succeeds and history/playtime updates. The detached thread
  returns immediately when both settings are off; otherwise
  `run_post_launch_helpers` runs two independent helpers: Guard
  `Request::GameStarted` only when `game_guard_enabled` is on (once; profile
  from `load_guard_profile_sync()`; basename `.exe` hint or empty-skip), and a
  deterministic loopback reference simulation with fixed seed `1` /
  `SchedulingPolicy::SingleBest` when `lower_ping_enabled` is true and
  `network_path_engine` is enabled (shared gated
  `start_reference_simulation_sync`). `lower_ping_enabled` never activates
  Guard; Guard never starts Network Path; neither helper's error prevents the
  other. Errors are non-secret `eprintln!` lines and never fail/block the
  launch. No route/profile/secret/adapter/system or Guard-state mutation
  occurs.
- **Persistence:** `LauncherSettings` adds `lower_ping_enabled: bool` default
  `false`, serialized camelCase as `lowerPingEnabled` and stored under
  `LowerPingEnabled` via field-scoped `settings_fields.rs` helpers
  (`update_json_object`, reload + verify) under the cross-process + in-process
  transaction lock; missing/legacy files load false,
  unknown keys are preserved, `GameGuardEnabled` is unchanged, corrupt files
  are still refused. No per-field serde defaults; UI settings builders include
  `lowerPingEnabled` and pass `changed: [fields]` to
  `set_launcher_settings`/`set_features`, merging only the fields returned by
  the backend so a late response cannot clobber an unrelated toggle.
  `export_settings`/`import_settings` refuse paths targeting reserved launcher
  data-store files.
- **Stabilization defects fixed in this pass:** (a) the post-launch helper
  used `lower_ping_enabled || game_guard_enabled` for Guard activation, so
  Lower the Ping! ON could send `GameStarted` while Game Guard was off — now
  guarded solely by `game_guard_enabled` with a full truth-table test;
  (b) the main-view copy/status implied automatic acceleration — now states
  local simulation/diagnostics, no game-traffic routing, no guaranteed ping
  reduction, with a degraded state when the engine flag is off; (c) the
  transactional `set_lower_ping_enabled` command existed but was not wired
  into the Tauri handler/ACL/JS allowlist and the UI still performed two
  independent writes — now wired across all layers and used by the switch
  with rollback/verification and authoritative reconciliation.
- **Verified gates (this pass, Windows host):** `cargo fmt --all -- --check`
  exit 0; Clippy `-D warnings` exit 0 (0 warnings); 512 workspace release
  tests passed; 16 JS test files / 110 tests passed; line limits passed;
  `git diff --check` exit 0; `cargo audit` exit 0 (0 vulnerabilities, existing
  allowed `chrono` unmaintained warning); `cargo deny check` exit 0;
  `build.ps1` exit 0 (`dist/Setup.exe`, 8.16 MB); CODEMAP regenerated.
  (The subsequent concurrency audit pass reran fmt, Clippy, 523 workspace
  tests, 110 JS tests, line limits, `git diff --check`, and CODEMAP; it did
  not rerun `cargo audit`, `cargo deny`, or `build.ps1`.)
- **Not run here (approval recorded in
  `docs/BUILD_REPORTS/PENDING_APPROVALS.md`):** interactive WebView2 desktop
  smoke of the switch/Advanced sheet and real game launch with Guard/simulation
  auto-run (including a safe controlled test executable); elevated route
  apply/restore; live relay/SOCKS5 game traffic; any anti-cheat-protected
  game; any internet latency comparison. No ping-reduction claim is made.

## 9. Independent concurrency audit and final stabilization (2026-12-19)

This pass verified and corrected concurrent writers of `settings.json` and
`features.json` across the workspace. No commit, stage, push, branch switch,
or change to `main` was performed; all changes remain uncommitted on
`feature/user-mode-network-path-engine` (HEAD `025ec14`, main `cdb9144`).

- **Defects found and fixed:**
  1. `set_lower_ping_enabled` had a private `TRANSACTION_LOCK` while
     `set_launcher_settings`, `set_features`, and `set_media_credentials_sync`
     used only per-file `json_store` locks, so a Lower Ping! transaction could
     interleave with unrelated settings/feature writes.
  2. Settings and feature saves wrote full caller-supplied objects from stale
     UI snapshots, so concurrent writers could lose each other's updates or
     resurrect stale values (including during rollback).
  3. Lower Ping! rollback rewrote the full previous settings/features objects,
     which could clobber concurrent unrelated mutations; the first-write
     failure path did not account for an ambiguous write that had actually
     applied.
  4. The UI's settings/feature commands sent whole objects without a
     changed-field protocol, so a late response could overwrite a newer
     unrelated toggle; export/import paths could target live data-store files.
  5. Lower Ping! store errors could include paths; they are now mapped to fixed
     non-secret categories, and `json_store` lock/corrupt messages no longer
     include paths.
- **Architecture implemented:** shared `settings_tx::lock_settings_transaction()`
  mutex acquired by every in-process settings/features reader/writer (see the
  writer table and lock ordering in section 4.1); field-scoped persistence in
  `settings_fields.rs`; rollback rewrites only `LowerPingEnabled`; UI
  `changed: [fields]` protocol with returned-field merge; reserved data-file
  refusal in export/import. `audio::apply_settings_mix` runs after the
  settings lock is released; no lock is held across route operations,
  simulator start/stop, network I/O, or UI calls.
- **Deterministic concurrency tests (10 new, all passing):**
  `settings_tx::tests` — `parallel_independent_feature_updates_do_not_lose_each_other`,
  `parallel_settings_field_updates_do_not_lose_each_other`;
  `lower_ping_commands::concurrency_tests` —
  `lower_ping_on_serializes_with_concurrent_settings_and_feature_updates`,
  `feature_write_failure_rolls_back_only_lower_ping_and_preserves_concurrent_mutation`,
  `failed_rollback_reports_inconsistent_state_and_recovers_after_later_updates`,
  `concurrent_on_and_off_requests_are_serialized_without_partial_state`;
  `lower_ping_commands::file_concurrency_tests` (real files) —
  `parallel_lower_ping_on_and_unrelated_file_updates_preserve_all`,
  `simultaneous_requests_converge_to_consistent_persisted_state`,
  `restart_after_partial_on_is_detectable_and_recovers_without_data_loss`,
  `on_off_interleaving_with_reload_never_observes_contradictory_state`. Also
  added `ambiguous_first_write_failure_rolls_back_only_lower_ping_and_writes_no_features`.
  Tests use barriers/channels/injected stores, assert complete persisted
  objects, and loop multiple iterations; the concurrency suite was run
  repeatedly (3 consecutive passes) with no flakes.
- **Race results:** A (Lower Ping ON vs unrelated feature update) — serialized,
  unrelated flag preserved; B (Lower Ping vs other settings update) — serialized
  and field-scoped, no stale overwrite; C (concurrent ON/OFF) — serialized,
  final state matches the last transaction, no partial persistence/deadlock;
  D (ON + forced feature write failure + concurrent unrelated update) —
  rollback restores only `LowerPingEnabled`, concurrent unrelated update
  preserved; E (two settings transactions on different fields) — both fields
  persisted, no lost update; F (restart during/after persistence) — simulated
  partial ON state is detected as degraded and recovered by OFF then ON with
  unknown keys preserved.
- **Known limits (as of that pass; cross-process protection added in section
  10):** multi-file persistence is best-effort compensation, not atomic across
  a crash; the in-process mutex alone did not serialize separate processes
  (per-file `json_store` locks still protected each RMW); Windows interactive
  WebView2 smoke and the controlled post-launch test were not performed in
  this pass (see `PENDING_APPROVALS.md` LP-01), so no interactive UI or
  real-launch claim is made.
- **Final gates rerun on the audit tree:** `cargo fmt --all -- --check` exit 0;
  `cargo clippy --workspace --all-targets -- -D warnings` exit 0 (0 warnings);
  `cargo test --workspace --release` 523 passed, 0 failed; concurrency suite
  3 consecutive passes; `node --test tools/test-*.mjs` 16 files / 110 tests
  passed; `tools/check-line-limits.ps1` passed; `git diff --check` exit 0;
  CODEMAP regenerated with `tools/gen-codemap.ps1`. `cargo audit`, `cargo
  deny`, and `build.ps1` were not rerun in this pass (last run recorded in
  section 6).

## 10. Cross-process transaction safety (2026-12-19, mandatory final fix)

The preceding audit left a real gap: `settings_tx.rs` was a process-local
mutex, so two independent Radial Launcher processes could interleave the
two-file Lower Ping! transaction. This pass implements and proves
cross-process protection.

- **Root cause:** a process-local mutex only orders threads in one process.
  Per-file `json_store` locks (`LockFileEx` on `{path}.lock` sidecars) are held
  only during one file's read-modify-write, so process A could write
  `LowerPingEnabled=true`, pause before `network_path_engine=true`, while
  process B completed an OFF/ON or unrelated write; A could then finish with a
  stale snapshot or roll back over B's newer state.
- **Single-instance investigation (not sufficient, not relied on):** the UI
  has `SingleInstanceGuard` (`agent_bridge.rs`) creating
  `Local\RadialLauncherUiMutex` in `main()`, but it is (1) gated by
  `features.tray_single_instance`, (2) created only after
  `shell_cli::handle_early_flags` (`--install`, `--uninstall`, `--help`,
  `--version`, `--generate`, `--media-report` exit before it), (3) not keyed
  by data directory, (4) not held across any transaction, and (5) not used by
  child/helper processes, `guard-agent` (its own `Local\RadialGuardAgentMutex`,
  which only reads `settings.json` in `library_load.rs`), `guard-cli`, or
  `guard-service` (which writes only its own ProgramData files). No other
  executable in the workspace writes `settings.json` or `features.json`.
  Therefore a real cross-process transaction lock was implemented.
- **OS locking primitive:** Windows named mutex via `CreateMutexW` with
  default same-user security and non-inheritable handle. Name:
  `Local\RadialLauncher.SettingsTx.<sha256>` where the hash input is the
  canonicalized, lowercased effective data directory
  (`FeaturesConfig::resolve_data_dir()`, honoring `RADIAL_LAUNCHER_DATA_DIR`;
  directory created first so first launch resolves). Equivalent path forms
  (`..`, forward slashes, trailing separator, case variants) share one mutex;
  independent data directories get distinct mutexes. `WaitForSingleObject`
  uses a bounded 10 s timeout: `WAIT_OBJECT_0` and `WAIT_ABANDONED` are
  acquired (`WAIT_ABANDONED` recorded), `WAIT_TIMEOUT` returns the non-secret
  error `the data store is busy or locked; try again`, other failures return
  `the data store lock could not be acquired`. RAII drop calls `ReleaseMutex`
  then `CloseHandle`; the guard holds the `!Send` in-process `MutexGuard`, so
  release stays on the owning thread. On process termination Windows releases
  the mutex automatically (no stale lock file, no manual cleanup). If no other
  process holds a handle, the kernel destroys the mutex object and the next
  process creates a fresh one; if a waiter already holds a handle, it receives
  `WAIT_ABANDONED`. `Local\` scopes the name to the current logon session,
  where all cooperating launcher processes for a user profile run.
- **Lock ordering (global, never reversed):** cross-process named mutex →
  in-process `SETTINGS_TRANSACTION_LOCK` → artwork configuration lock
  (credentials only) → `json_store` per-path mutex → `{path}.lock` sidecar.
  No lock is held across simulator start/stop, route operations, network I/O,
  audio (`apply_settings_mix` runs after the guard is released), or UI work.
- **Participating production code:** `settings_commands.rs`
  (`get_features_sync`, `set_features_sync`, `get_launcher_settings_sync`,
  `set_launcher_settings_sync`, used by the Tauri commands),
  `lower_ping_commands.rs` (`set_lower_ping_enabled_sync`, used by the
  command), and `media_resolve.rs::set_media_credentials_sync` (cross-process
  mutex before the artwork configuration lock). All call
  `settings_tx::lock_settings_transaction()` (returns `Result`; lock failures
  propagate, never false success). The writer table is in section 4.1.
- **Crash-window contract preserved:** the mutex serializes cooperating
  processes but does not make two files disk-atomic. A crash between the two
  writes still leaves `LowerPingEnabled=true` + `network_path_engine=false`;
  the next load/UI detects the degraded state, OFF then ON (or a later ON)
  recovers without touching unrelated fields/unknown keys, and recovery
  transactions are themselves serialized by the same lock. No journal was
  added. Non-cooperating external editors do not take the mutex (per-file
  `json_store` sidecar locks still protect each cooperating RMW).
- **Cross-process test harness (genuine OS processes):**
  `lower_ping_cross_process_tests.rs` declares fixtures/harness/child/race/
  rollback/lock/termination modules. Each child is the current test binary
  spawned with `--exact <child_worker_test> --nocapture --test-threads=1`,
  `RADIAL_LAUNCHER_DATA_DIR` set to an isolated temp directory, a role env
  var, and a trace-file env var. Handshakes are stdout lines
  (`READY`/`LOCKED`/`PARTIAL`/`RESULT`) and stdin commands (`GO`/`RELEASE`)
  with bounded channel/process waits (30 s handshake, 20 s exit; 5 ms polling
  only for process-exit and trace-line observation). Children call the real
  production sync entry points (`set_lower_ping_enabled_sync`,
  `set_launcher_settings_sync`, `set_features_sync`,
  `LauncherSettings::save_lower_ping_enabled`, `FileStore`,
  `update_lower_ping_in`). Test-only hooks: env
  `RADIAL_TX_TEST_FAIL_FEATURES_WRITE` makes `FileStore::save_features_network_path`
  return a failure (`#[cfg(test)]` only), `RADIAL_TX_TEST_LOCK_TIMEOUT_MS`
  shortens the wait for timeout tests (`#[cfg(test)]` only), and a
  `#[cfg(test)]` trace hook records `WAIT`/`ACQUIRE`/`RELEASE` lines to the
  trace file; the parent appends `KILLED` after terminating a holder. Tests
  serialize on a static mutex to bound memory on low-RAM hosts and clean up
  their temp dirs. Final assertions parse the complete persisted JSON objects.
- **Process-level test results (all passed; suite run 5 consecutive times
  plus full-workspace runs, 0 failures):**
  - **A — ON vs OFF:** `cross_process_on_vs_off_serializes_transactions`,
    2 processes × 5 iterations. Both returned ok (exit 0), distinct PIDs
    asserted; trace proves non-overlapping acquire/release and the last
    serialized role. Final JSON: if last is ON, `LowerPingEnabled=true` and
    `network_path_engine=true`; if last is OFF, `LowerPingEnabled=false` and
    `network_path_engine=true` (OFF never writes features; ON ran first).
    Last transaction's returned state equals persisted values; unrelated
    `GameGuardEnabled=true`, `SoundVolume=0.4`, unknown keys preserved.
  - **B — ON vs unrelated feature update:**
    `cross_process_on_vs_unrelated_feature_update_preserves_both`,
    2 processes × 5 iterations. Stale feature snapshot sets only
    `cinematic_mode=true`. Final JSON: `LowerPingEnabled=true`,
    `network_path_engine=true`, `cinematic_mode=true`, core flags true,
    `UnknownFeatureKey="keep"`; both exit 0.
  - **C — ON vs unrelated settings update:**
    `cross_process_on_vs_unrelated_settings_update_preserves_both`,
    2 processes × 5 iterations. Stale settings snapshot sets only
    `soundVolume=0.77`. Final JSON: `LowerPingEnabled=true`,
    `network_path_engine=true`, `SoundVolume=0.77`, `SoundsEnabled=true`,
    `GameGuardEnabled=true`, unknown keys preserved; both exit 0.
  - **D — rollback vs another process:**
    `cross_process_rollback_preserves_concurrent_unrelated_updates`,
    concurrent 3 processes × 3 iterations plus an ordered variant (feature and
    settings updates complete before the failing ON). Fault-injected ON fails
    with `Rolled back LowerPingEnabled` and `unrelated settings were left
    untouched`; final JSON: `LowerPingEnabled=false`,
    `network_path_engine=false`, `cinematic_mode=true`, `SoundVolume=0.66`
    (or `0.55` ordered), unknown keys preserved. Feature/settings processes
    exit 0; rollback touches only `LowerPingEnabled`.
  - **E — three processes:**
    `cross_process_three_processes_preserve_all_independent_updates`,
    3 distinct processes (PIDs set asserted, trace PID set equals them) × 3
    iterations. Final JSON: `LowerPingEnabled=true`,
    `network_path_engine=true`, `themes_json=true`, `SoundVolume=0.82`,
    unknown keys preserved; all exit 0.
  - **F — termination/abandoned/timeout:**
    `cross_process_termination_releases_lock_and_recovers`.
    F1: holder A owns the mutex; B opens a handle and blocks in
    `WaitForSingleObject` (its `WAIT` trace line observed), A is terminated
    (nonzero exit code asserted, `KILLED` recorded), B acquires with
    `WAIT_ABANDONED` (`abandoned=true`) and completes ON (`true/true`), exit 0.
    F2: A is killed after writing `LowerPingEnabled=true` before the features
    write; persisted state is `true/false`, a fresh process reports
    `degraded=true`, then OFF (`false/false`) and ON (`true/true`) recover with
    unknown keys preserved. F3: while A holds the mutex, B with a 300 ms
    timeout returns the busy/locked error and writes nothing; after A releases
    (graceful `RELEASE`), C completes ON.
  - **G — separate data directories:**
    `cross_process_separate_data_directories_do_not_block`. While A holds
    dir A's mutex, B completes ON on dir B (exit 0) without blocking; dir A's
    JSON stays untouched (`LowerPingEnabled=false`,
    `network_path_engine=false`), dir B becomes `true/true`.
  - **H — equivalent directory paths:**
    `cross_process_equivalent_data_directory_paths_share_lock`. A holds the
    lock via the canonical path; three separate processes using `nested\..`,
    forward-slash + trailing separator, and uppercase aliases each fail with
    busy/locked (250 ms timeout), proving the same mutex; after release a
    process using the `..` alias completes ON on the same files (`true/true`).
  - **I — restart/recovery:**
    `cross_process_restart_and_recovery_paths`. Fresh processes observe
    successful ON (`true/true`, `degraded=false`), successful OFF
    (`false/true`, engine and Guard untouched), and rollback
    (`false/true`, `SoundVolume=0.4`, `GameGuardEnabled=true`,
    `cinematicMode=false`, unknown keys preserved) with raw JSON inspected
    under the lock. Interrupted partial ON + termination recovery is covered
    in F2.
- **Windows validation actually performed:** the cross-process suite ran on
  the Windows host (Windows named mutex + real files, child processes). The
  interactive WebView2 smoke and controlled post-launch test remain not
  performed (host had ~0.9 GB free of 7.32 GB RAM; `shell_cli.rs` has no safe
  headless launch flag); approval-gated live/elevated tests remain pending in
  `PENDING_APPROVALS.md`. No production ping-acceleration claim is made.
