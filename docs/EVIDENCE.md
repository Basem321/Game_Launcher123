# Evidence

What is proven automatically today, what was measured, and what is not yet
proven. Nothing here claims a real-game ping improvement.

## Automated evidence (re-run with the gates in `docs/STATUS.md`)

- Workspace tests (`cargo test --workspace --release`): all pass, including
  - RNP1 protocol golden/negative cases, replay window, key rotation, relay
    integration (`crates/network-path/tests/relay_integration.rs`), standalone
    relay server tests (`crates/relay`), steering loopback E2E with real relay
    + UDP echo, loss/reordering/duplication, relay-death fail-open, and
    out-of-scope packets (`crates/steering/tests/steering_e2e.rs`).
  - Lower Ping remote commands/consent/steering gate tests; settings/features
    cross-process transaction tests; Guard adaptive exclusion tests (helper and
    relay are protected tunnel owners).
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
  allowlists, Lower Ping copy/states, hero backdrop planner and source
  contracts, navigation, cards, dropdowns, sounds, line limits.
- Source line limits (`tools/check-line-limits.ps1`): all Rust and
  non-vendored JS files under `crates/` are ≤ 299 lines.
- Distribution secrets check (`tools/check-distribution-secrets.ps1`): passes
  with empty defaults; fails (exit 1) with a synthetic non-empty temp file
  without printing the value.
- Documentation link check (`node tools/check-doc-links.mjs`): all relative
  Markdown links resolve.

## Measured (loopback, not internet)

From the archived Network Path benchmark report (AMD Ryzen 5 7535HS, Windows 11
10.0.26300, release profile, loopback only):

| Benchmark | Result |
|---|---|
| Protocol seal / open (1200 B payload) | ~6.8 µs / ~6.6 µs mean |
| Replay window sequential | ~0.027 µs/op |
| Multipath simulation (single-best / duplication / adaptive) | ~114 / ~129 / ~108 µs per scenario |
| Local direct relay loopback RTT (256 B) | ~3.1 ms (dominated by 1 ms idle tick) |
| Route preview/apply/restore (in-memory) | ~2.7 µs/cycle |

These numbers prove bounded local cost only; they are not internet-latency or
real-game measurements.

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

### Not yet proven (owner-run)

- Real internet direct-vs-relay measurement written to `lower_ping_results.json`
  (`--lower-ping-ab`, `scripts/user/lower-ping-ab.ps1`).
- Real game traffic through the Wintun steering helper on an approved machine
  (`scripts/elevated/verify-steering.ps1`), including anti-cheat-protected
  games with explicit per-game consent.
- Guard gameplay A/B (real non-anti-cheat game, Guard ON/OFF), `M-03` NetQoS
  throttle A/B, and any kernel anti-cheat game (`A-LIVE-04`, blocked by
  default).
- Clean-VM installer run with `-HardenService`, code signing, auto-update
  manifest signing, media proxy deployment, and update signing key generation.

See `docs/LIVE_CHECKLIST.md` for the exact owner steps and approvals.
