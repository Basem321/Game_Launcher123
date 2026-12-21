# Evidence

What is proven automatically today, what was measured, and what is not yet
proven. Nothing here claims a base ISP or server ping improvement.

## Automated evidence (re-run with the gates in `docs/STATUS.md`)

- Workspace tests (`cargo test --workspace --release`): all pass, including
  - Lower Ping! Local Anti-Spike tests: transactional `set_lower_ping_enabled`
    (ON/OFF, verify, rollback), cross-process lock/rollback/termination tests,
    legacy JSON compatibility (`lower_ping_remote`, `lower_ping_steering`,
    removed legacy keys ignored/preserved), Guard-only `Active` gating
    (`guard_probe.rs`), read-only adapter diagnostics/warnings/probe status,
    and per-game anti-cheat consent (fail closed on corrupt store, explicit
    acknowledgement, withdrawal).
  - Read-only Network Path commands: exactly `network_path_status`,
    `network_path_list_adapters`, `network_path_diagnostics`; legacy files are
    presence-checked only and never parsed/written; no route/simulator/secret/
    peer/profile command exists.
  - Guard adaptive exclusion tests (VPN/tunnel owners, audio, foreground,
    services, security tools) and tuning gate behavior.
  - Auto-update: valid signed manifest, tampered signature/body, wrong key,
    placeholder refusal, downgrade refusal, installer SHA-256 mismatch,
    confirmation required, previous-installer retention, check-only never
    downloads (`auto_update_tests.rs`).
  - Artwork: image dimension parsing (PNG/JPEG/GIF/WebP), golden Steam ladder
    fixture (`tests/fixtures/media/steam_ladder_golden.json`), 100-game 404
    fixture (`tests/fixtures/media/steam_404_100_games.json`), mock-transport
    ladder selection, hero cache/backoff/Retry-After/offline first run, local
    Xbox/`.url` art with traversal rejection, media health summary.
- JavaScript contract tests (`node --test tools/test-*.mjs`): UI/backend
  allowlists, Local Anti-Spike copy/states, consent dialog, hero backdrop
  planner and source contracts, navigation, cards, dropdowns, sounds, line
  limits. `test-lower-ping.mjs` and `test-network-path-panel.mjs` assert zero
  relay/VPS/kernel-driver/hosted-proxy-deployment references remain.
  `test-media-service.mjs` asserts no key dialog anywhere, the online media
  toggle + disclosure + install-id reset, attribution links, removed
  key-bearing commands, the low-res backdrop guard, and no secrets in deploy
  files. `test-no-committed-secrets.mjs` proves the committed-secret scanner
  detects planted synthetic values and ignores placeholders.
- Online media Worker (`cd proxy && node --test test/*.test.mjs`): mocked
  fetch/storage tests for routing/404/methods, validation and injection,
  normalization, cache hit/miss/stale/negative, coalescing, token refresh on
  401, upstream 429/5xx, token bucket/queue, per-IP/install limits, daily
  budget, maintenance, SGDB host filtering, and no secret/token in responses
  or errors. No live network call is made.
- Online media client (mock transport): IGDB-first merge and stored-id reuse,
  IGDB no match → keyless Steam, IGDB without art keeps metadata and fills art
  from Steam, per-field best image across IGDB/SteamGridDB/Steam, low-res
  rejection, Steam AppID exact match, title gate, Fix Match override, SGDB
  host allowlist, `Retry-After` backoff, 10-minute circuit breaker, toggle off
  / empty URL = zero Worker calls, and a 100-game fixture where the Worker
  answers 503 and every game still resolves (50 keyless Steam, 50 designed
  fallback, fewer than 20 Worker calls).
- Source line limits (`tools/check-line-limits.ps1`): all Rust and
  non-vendored JS files under `crates/` are ≤ 299 lines.
- Distribution secrets check (`tools/check-distribution-secrets.ps1`): passes
  with empty defaults; fails (exit 1) with a synthetic non-empty temp file
  without printing the value. `git ls-files crates/media/src/Secrets.rs` is
  empty.
- Documentation link check (`node tools/check-doc-links.mjs`): all relative
  Markdown links resolve.
- Unsafe inventory (`node tools/gen-unsafe-inventory.mjs --check`): passes;
  `docs/UNSAFE_INVENTORY.md` is generated from a lexical scan of all `.rs` files
  under `crates/` and both CI jobs fail if it is stale.
- Local-only removal (`D-LOCAL-ONLY`): workspace members `crates/relay` and
  `crates/steering` are gone; `Cargo.lock` no longer contains `x25519-dalek`
  and `cargo tree -i chrono` prints nothing; no runtime code, build/install
  script, or active doc references the removed relay server, steering helper,
  TUN driver, or relay-setup artifacts (outside historical notes in
  `docs/DECISIONS.md`). The only hosted component reintroduced afterwards is
  the free-plan media metadata Worker (`proxy/`, `D15`, `docs/PROXY.md`).
- Committed-secret scan (`node tools/check-committed-secrets.mjs`): PASS on
  the tree; never prints values.

## Owner review follow-up (2026-12-20, updated 2026-12-21)

- **Advisory remediation**: `ed25519-dalek` 3.0.0 / `curve25519-dalek` 5.1.0
  remain for auto-update manifest verification; the `x25519-dalek` remote
  relay stack was removed by `D-LOCAL-ONLY`. `cargo audit` reports only the
  unmaintained `chrono 0.4.45` warning (an optional `serde_with` dependency in
  `Cargo.lock`, absent from the resolved graph and documented, not ignored, in
  `deny.toml`); `cargo deny check` passes advisories, bans, licenses, and
  sources.
- **Guard/Needs Guard**: `guard_probe.rs` probes `RadialGuard` read-only
  (`OpenSCManagerW`/`OpenServiceW`/`QueryServiceStatusEx`, `SERVICE_RUNNING`
  only); `lower_ping_local_status` reports `guardRunning`, and the UI shows
  **Needs Guard** instead of Active while the service is not running. Tests:
  `only_service_running_state_counts_as_guard_running` and the JS test
  "ON maps Needs Guard / Blocked / Degraded / unreadable status honestly".
- **Read-only diagnostics**: `network_path_diagnostics` returns the adapter
  summary, pure local warnings (Wi-Fi, VPN/tunnel, multiple adapters,
  background traffic), and an honest `probe_status` (`not_run`, `available:
  false`, null RTT/jitter/loss). `lower_ping_local_status` includes the same
  `localDiagnostics` payload. Tests cover warnings and probe status.

## Owner-run live evidence (2026-12-07 to 2026-12-09)

These runs happened on the owner's machine with the installed Release build.
Raw logs/JSON were removed from the tree in Phase 7; they remain in git tag
`archive/docs-pre-cleanup` and owner-run scripts now write fresh evidence to
`evidence/live/` and `evidence/adaptive/` (gitignored). None of this is a
real-game ping-improvement claim.

### Adaptive Bandwidth Guard calibration (2026-12-07 / 2026-12-08)

Synthetic HTTP load only (`speed.cloudflare.com`), `notepad.exe` session hint;
no game or anti-cheat process was started.

- **Guard-off load response** (30 s and 60 s phases): idle internet median
  64 ms; under load the median moved only +1..+9 ms, but P95 rose to
  265–491 ms and upstream load produced the largest jitter (44.8–71.7 ms).
  This supports the median-based `DEGRADE_THRESHOLD_MS = 20` and
  `DEGRADE_TIMEOUT_MS = 5000`.
- **Guard-on synthetic upload** (`curl.exe` offender): throttle and escalation
  to stage-2 suspension were observed, but a protected-control run produced the
  same P95 range with zero actions — no RTT improvement is claimed.
- **Tuning A/B (randomized, gate requires ≥3 rounds and ≥10% P95 gain on every
  target):**

  | Candidate | Rounds × duration | Worst-target Δ P95 | Decision |
  |---|---|---:|---|
  | `tcp_ack` (first run) | 3 × 30 s | +11.11% | Passed screen, required confirmation |
  | `tcp_ack` (confirmation) | 5 × 60 s | −188.99% | **Rejected** |
  | `dscp_offender` | 3 × 30 s | −38.18% | **Rejected** |
  | `dscp_game` | 3 × 30 s | −147.22% | **Rejected** |
  | `core_parking` | 3 × 30 s | +21.90% | **Invalid** (`CPMINCORES` was already 100) |

  Final gate state: **absent**; every candidate restored; DSCP,
  `TcpAckFrequency`, and `CPMINCORES` tuning stays disabled.
- **Rollback (`live-rollback.ps1`)**: **18/18 checks passed** for normal
  session, simulated service crash, and simulated power-scheme change; no
  journal, QoS policy, registry fixture, or test process remained.
- **Safe scenario batch**: guilty download (throttle → suspend → keep, measured
  121.75 → 94.0 ms after suspension), VPN owner untouched, active VPN adapter
  stand-down, voice-app safety net (throttle only), external congestion (no
  action + recorded external cause) passed. The first active-voice-call run
  **failed** (session-0 service could not see the user's Core Audio session);
  fixed with the in-session `guard-agent` `SessionContext` report.
- **A-LIVE-06 re-run (2026-12-08)**: 90 s `audio` (**8/8**) and `foreground`
  (**9/9**) scenarios passed on the installed build; 32 and 28
  `SESSION CONTEXT` lines reported PIDs 1328 and 15716; zero decisions touched
  either loader.

### Elevated Guard verification (2026-12-09)

Installed binaries matched `target\release` byte-for-byte
(`guard-service.exe` SHA-256 `A8905853…0DDF`).

- **P9-LIVE-01 — PASS**: service Running, `RadialGuardKernelProcess` ETW
  stopped while idle, uninstall refused while a journal was locked, agent
  restored afterwards.
- **P2-LIVE-01 — PASS**: 0 ICMP probe log lines over 120 s with Guard inactive.
- **N-01 — PASS**: temporary HKLM key create/write/keep/delete/rollback.
- **P9-LIVE-02 (idle) — PASS**: `guard-service` 0.92 MB + `guard-agent`
  1.28 MB = **2.20 MB** combined Private Working Set (target `< 15 MB`); ping
  baseline 30 samples, mean 74.8 ms, P95 78 ms, 0% loss. Gameplay A/B pending.
- **Pipe squatting (non-elevated) — PASS**: all three Guard pipes refused a
  second instance from a medium-integrity session.

### Not yet proven (owner-run, free local)

- Local Anti-Spike Mode with RadialGuard running during a real game session
  (`ping-ab.ps1` before/after statistics; no base ISP/server ping claim).
- Real game session record from `scripts/user/game-session.ps1`.
- Guard gameplay A/B (real non-anti-cheat game, Guard ON/OFF) and any
  anti-cheat-protected game with explicit per-game consent.
- Clean-VM installer run with `-HardenService`, optional free local Ed25519
  update key generation, and media health on a real library.
- Deploying the media Worker was completed by the owner on 2026-12-21
  (`https://radial-media.kmr402050.workers.dev`); `proxy/smoke.mjs` resolved
  31/63 titles fully before the unpaced burst hit the per-IP `429` limit, with
  3 transient `503`s and 3 warm-pass network errors. Numbers are in
  `docs/PROXY.md` → Measured results and `proxy/smoke.json`; a paced full run
  and the key rotation are still owner work.

See `docs/LIVE_CHECKLIST.md` for the exact owner steps and approvals.
