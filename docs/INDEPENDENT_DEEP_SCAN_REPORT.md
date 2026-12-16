# Independent Deep Scan Report — Radial Launcher

- **Branch:** `audit/independent-deep-scan`
- **Start (base) SHA:** `769a59712d47b660632285b21aa7dcb0ca794da4` (`origin/main` at scan start, 0 ahead / 0 behind)
- **Final SHA:** the audit commit introducing this report on `audit/independent-deep-scan` (see PR head; a commit cannot contain its own hash)
- **Date:** 2026-12-16
- **Environment:** Windows 11 Home Single Language, PowerShell 5.1.26100.9818, rustc/cargo 1.100.0, Node v22.19.0
- **Historical findings:** `docs/BUGS_REPORT.md` (142 findings) was consulted only to avoid duplicates. All findings below are new (`IND-*` IDs).

## Executive Summary

| Item | Value |
|---|---|
| Tracked files at base | 560 (263 `.rs` ≈ 39,975 lines; 30 `.js`/`.mjs` ≈ 4,104 lines; 39 `.ps1` ≈ 4,488 lines) |
| Reviewed in depth | All frontend JS (`app.js`, `index.html`, every `ui/modules/*.js`, `hero_adapter.js`, `hero.html`) read in full; backend read across discovery, media, IPC, settings/json store, library/launch/playtime, artwork commands, and Guard policy/journal entry points |
| Not exhaustively reviewed | Line-by-line internals of the 312 `unsafe` blocks in Guard Windows/ETW code; live-network media providers (no keys in this environment); destructive installer scenarios (prohibited on this machine); spike crates under `crates/spike*` beyond inventory |
| Confirmed new bugs | 3 (2 medium, 1 low) — all fixed on this branch with regression tests |
| Candidates investigated and cleared | 7 (see "Candidates cleared" below) |
| Rust tests | 398 passed, 0 failed (baseline identical: 398) |
| JS tests | 60 passed, 0 failed (49 pre-existing + 11 new) |
| Release risk | Low–moderate. All confirmed defects were UI-state defects in the launcher front end; no Rust, Guard-safety, launch-path, or data-schema behavior was changed. Residual risk is concentrated in behavior that automation cannot reach (real WebView2 pointer/CSS-rotation rendering, live Guard service, installer), which is why manual Windows validation is required before merge. |

This scan does **not** claim the codebase is free of other defects. Coverage limits are listed under Remaining Risks.

### Candidates cleared (investigated, not confirmed as bugs)

1. **Spin target slice out of range** — `SpinPlanner::plan_spin` in `crates/core/src/wheel.rs` applies `target_slice % slice_count`. Not a bug.
2. **Item-menu `game.UniqueId.toLowerCase()`** — every wheel/synthetic/franchise item is constructed with a `UniqueId` string before reaching the menu. Not reachable as a crash.
3. **Duplicate `itemIcon`/`requestGameIcon`** — `IconDataUrl` is never populated by Rust and `images_per_slice` is handled separately; the duplication is intentional layering, not a defect.
4. **Hero-media update race** — already guarded by `heroGeneration` and terminal `stopVideo` logic in `hero_adapter.js`/`hero.html`.
5. **Fix Match artwork invalidation (card art)** — works via the `radial-artwork-invalidate` event plus backend sidecar invalidation under the per-stem lock in `media_override.rs`. (A low-risk session-cache nuance for local art remains; see Remaining Risks.)
6. **`persistMode`** — localStorage write failures are caught and the backend remains authoritative.
7. **Dead guard-panel tab code** — unreachable/dead only; no behavioral defect confirmed.

## New Bug Findings

Line numbers refer to the fixed tree. Pre-fix locations are described in Root cause.

| ID | Severity | Component | File:Line | Root cause | Reproduction | Fix | Regression test |
|---|---|---|---|---|---|---|---|
| IND-01 | Medium | Cards View / wheel shared state | `crates/launcher-ui/ui/modules/cards.js:221`, `navigation.js:50` | Cards filtering/sorting mutated the shared `visibleGames`/`page`/`selected`. A one-way `cardsActivated` flag made the 600 ms sync tick keep calling `applyFiltered()` in wheel mode, so background media resolutions reshuffled the wheel mid-hover/mid-spin, and switching back to the wheel kept the cards sort (pinned games lost their lead) and any active card filter. | Open Cards View, sort/filter, switch back to the wheel: wheel order is the cards order. Stay in wheel mode after having opened Cards once and let media resolve: wheel list/page/selection jump without user input. | Removed `cardsActivated`. Card filtering now applies **only** while `mode === "cards"` (sync tick, search/sort/time refilter, collection change, `clearFilters`). Leaving Cards calls `restoreWheelSelection()` (`navigation.js:50`), which rebuilds the wheel list (`sortedGames()`, or the intentional order for synthetic Timeline/Random/Wrapped wheels) and re-selects the currently displayed game by identity, clamping otherwise. | `tools/test-cards-mode-isolation.mjs` (4 tests: ordering restore, tick isolation in wheel mode, filtering still works in cards mode, synthetic order preserved) |
| IND-02 | Medium | Wheel spin / pointer interaction | `crates/launcher-ui/ui/modules/state.js:135`, `spin.js:56`, `wheel-render.js:115,238,254,274`, `wheel-franchise.js:74` | The spin flag was module-local to `spin.js`, invisible to `wheel-render.js`. The wheel rotates via CSS, but hover/leave/click hit-testing uses unrotated slice angles. A mid-spin `mouseleave` therefore committed the wrong slice and defeated the spin landing check (BUG-116 guard), and a mid-spin click could launch the visually wrong game. | Start a spin (Surprise Me), move/leave the pointer or click during rotation: selection commits to a slice that is not under the pointer at rest. | `spinInProgress` hoisted to shared `state.spinInProgress` (set in `spinToRandom` before the backend call, cleared on settle). New `wheelInteractionEnabled()` gate suppresses `applyHover`, slice `mouseleave`, slice `click`, the SVG `pointermove` hit-test, and franchise-popout hover while spinning. Keyboard selection during a spin is intentionally still allowed and protected by the existing landing check. | `tools/test-spin-hover-guard.mjs` (3 tests: gate follows the flag, no local flag remains, all five handlers gated) |
| IND-03 | Low | Wheel slice playtime label | `crates/launcher-ui/ui/modules/collections.js:44`, `wheel-render.js:211` | `formatPlaytime()` emits `"12.5h played"` / `"45m played"` (no space before the unit), but the slice label used `.replace(" h played", "h")`, which never matches. Every ≤6-slice wheel showed the full `" played"` wording instead of the intended compact label. | Any game with playtime on a small wheel: slice shows `12.5h played` instead of `12.5h` (`45m played` instead of `45m`). | Added `formatPlaytimeCompact()` (strips only the ` played` suffix); wheel slices use it. Cards keep the full `formatPlaytime()` wording. | `tools/test-playtime-compact-label.mjs` (4 tests: hours, minutes, empty-for-zero, structural check that the dead replacement is gone) |

No Rust code was changed by these fixes. Game-launch behavior, user data schemas, hero messages, and Guard invariants are untouched.

## Component Coverage

| Component | Coverage | Method |
|---|---|---|
| `crates/launcher-ui/ui/*` (frontend) | Full read of every module; 3 defects confirmed and fixed | Manual review + Node DOM-stub/source tests (`node --test tools/test-*.mjs`) |
| `crates/launcher-ui/src/*` (Tauri commands: library, launch, artwork, media, settings) | Read: launch/trusted-launch path, playtime, artwork/media commands and resolvers, settings, features | Manual review; existing Rust suite (launcher-ui tests green) |
| `crates/core` | Read: wheel math/`SpinPlanner`, naming/parsing, Guard policy/journal contracts | Manual review; candidate cleared by modulo check |
| `crates/discovery` (providers, dedup, library cache, scan service, Steam) | Read: folder scan, dedup, cache, scan service, Steam provider | Manual review; existing Rust suite green |
| `crates/media` (resolver pipeline, cache, failure cache, sources) | Read: resolver/cache/sources | Manual review; existing Rust suite green |
| `crates/ipc` (wire, pipe server, session context) | Read: framed protocol, pipe server, `session_context.rs` | Manual review; existing Rust suite green |
| `crates/guard-service`, `guard-agent`, `guard-cli` | Guideline-level review of adaptive-engine entry points, session-context trust rules, journal-before-mutation ordering; **not** line-by-line over all 312 `unsafe` blocks / ETW internals | Manual review against AGENTS.md safety invariants; no Guard code changed |
| `installer/`, `scripts/`, `tools/` (PowerShell) | AST-parsed all 39 tracked `.ps1`; key scripts read | PowerShell parser validation (below); **no installer executed** |
| `assets/`, `docs/` data files | Inventoried; schemas spot-checked for compatibility statements | `git ls-files` inventory |
| Spike crates (`crates/spike01-service`, `spike05-etw`, `spike06-suspend`, `spike07-pipe`) | Inventoried only | Out of release path |
| Generated/untracked (`target/`, `artifacts/`, `crates/launcher-ui/gen/`) | Excluded from source review | — |

Process note: two read-only backend-audit subagents were launched in parallel with the frontend work but both terminated on a provider free-usage limit before returning results. Backend coverage above therefore rests on the primary agent's review only; no subagent findings were incorporated unverified.

## Test Evidence

All commands run on the environment listed at the top, on branch `audit/independent-deep-scan`, after the fixes (Rust suite also run at baseline before fixes: identical 398-pass result).

| Command | Result | Exit code | Count / notes |
|---|---|---|---|
| `cargo fmt --all -- --check` | Pass (no diffs) | 0 | — |
| `cargo clippy --workspace --all-targets --release -- -D warnings` | Pass, `Finished release profile in 35.71s` | 0 | Log: `artifacts/clippy-audit.log` |
| `cargo test --workspace --release --locked` | Pass | 0 | 398 passed, 0 failed, 0 ignored across all suites (31+2+140+105+40+3+1+35+2+20+2+11+1+5); log: `artifacts/test-audit.log` |
| `cargo build --workspace --release --locked` | Pass, `Finished release profile in 4m 21s` | 0 | Log: `artifacts/build-audit.log` |
| `node --test tools/test-*.mjs` | Pass | 0 | 60 passed, 0 failed (49 pre-existing + 11 new); log: `artifacts/js-audit.log` |
| `node --check` on every `crates/launcher-ui/ui/**/*.js` | Pass | 0 | 0 syntax failures |
| PowerShell AST parse of all 39 tracked `.ps1` (`Parser::ParseFile`) | Pass | 0 | 39 files, 0 parse errors |
| `powershell -File .\tools\check-line-limits.ps1` | Pass | 0 | All Rust/non-vendored JS under `crates/` ≤ 299 lines |

New regression tests:

- `tools/test-cards-mode-isolation.mjs` — behavioral (DOM-stub harness around the real `cards.js`): IND-01.
- `tools/test-playtime-compact-label.mjs` — behavioral units plus one structural source assertion: IND-03.
- `tools/test-spin-hover-guard.mjs` — behavioral gate unit plus structural source assertions (existing repo convention for handler wiring): IND-02.

## Runtime Verification

What was actually executed:

- **Compiled and unit-tested** the full Rust workspace in release mode (above). This exercises Rust logic on this Windows machine but does not launch the GUI.
- **Executed the JS test suites in Node** with DOM stubs/source assertions. This verifies state logic and wiring, not real WebView2 rendering, CSS-transition rotation, or native pointer hit-testing.

What was **not** done (no claim is made for these):

- No manual GUI session in the real Tauri/WebView2 shell (cards↔wheel switching, spin-with-pointer, slice labels seen on screen).
- No game was launched through the trusted-launch path.
- No Guard service/agent live run, no admin/anti-cheat-environment run — per AGENTS.md these require approval and a `PENDING_APPROVALS.md` entry.
- No installer (`Setup.exe`/`build.ps1` staging) execution; destructive installer scenarios were prohibited on the developer machine.
- No live-network media resolution (no API keys present, by design).

## Remaining Risks

1. **Real-shell pointer behavior (IND-02/IND-01 fixes):** the spin gate and cards/wheel restore are verified logically, but CSS-rotation pointer geometry in WebView2 must be confirmed by a human session: spin while hovering/leaving/clicking; switch cards→wheel with filters active; confirm pinned order and displayed-game selection.
2. **Local-art session cache:** after Fix Match, card art invalidates correctly, but `state.localArtCache` entries keyed by label can remain stale within a session until trimmed. Low severity; not changed to avoid behavior risk.
3. **Guard unsafe internals:** 312 `unsafe` blocks (ETW/Windows interop) received guideline-level, not exhaustive line-by-line, review. No Guard code was modified.
4. **Subagent audits did not return** (provider free-usage limit). An independent second pass over discovery/media/ipc/guard by a human or a fresh agent remains worthwhile.
5. **Installer/runtime-only paths** (service install, ACLs, per-user shell keys, tray/hotkey, gamepad, audio devices) are untested by this audit.
6. **Pre-existing test-count drift:** AGENTS.md states 267 tests; actual suite is 398. Documentation only; not changed here.

## Final Verdict

READY FOR MANUAL WINDOWS VALIDATION
