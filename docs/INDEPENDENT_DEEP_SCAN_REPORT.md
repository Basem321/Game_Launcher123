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

---

# Phase 2 - Deep Scan Completion (2026-12-17)

The Phase 1 report above is preserved verbatim. Phase 2 extends the scan with the remaining backend unsafe/FFI review, provider and Guard fixes, mutation testing, dependency remediation, provider API integration tests, Semgrep re-run, and isolated native Release E2E runs on Windows.

- **Branch:** `audit/independent-deep-scan` (base `769a597`; Phase 1 report commit `2540d47`)
- **Phase 2 code SHA (release binary used for final E2E):** `9ceba36b0e372bf0cfd38218c69cc50e328253a0`
- **Phase 2 implementation commits:** `ca130a4` (UI spin completion + hero video), `fd0022e` (Guard FFI/shutdown), `6efa5c0` (policy mutation tests), `5892e78` (provider validation + API tests), `dc482f5` (dependency remediation), `cce94f4` (E2E harness), `979ec64` (toolchain/ledger docs), `9ceba36` (deterministic seeded E2E). This report is added in a subsequent docs-only commit; a commit cannot contain its own hash.
- **Environment:** Windows 11 Home Single Language, PowerShell 5.1.26100.9818, rustc/cargo 1.100.0, portable Node v22.24.0 / npm 10.9.9 (host Node v22.19.0 / npm 11.6.1 is below the WebdriverIO 10.2 engine range), Python 3.13.7, Edge/WebView2 159.0.4402.55, tauri-driver 2.2.0, WebdriverIO 10.2.0, `@wdio/tauri-service` 1.5.1, cargo-audit 0.23.0, cargo-deny 0.22.3, cargo-mutants 27.1.0, Semgrep 1.189.0.

## Phase 2 Executive Summary

| Item | Result |
|---|---|
| New Phase 2 findings | 3 confirmed defects fixed: IND-04 (Guard service unsafe FFI bounds/alignment + stop-event close race), IND-05 (provider response validation), IND-06 (hero video URL/error recovery safety) |
| Phase 1 finding completed | IND-02 finished: remaining pointer paths and reentrant spin guard gated, tests expanded; verified in native E2E pointer sweep |
| Unsafe ledger | 52 files / 143 file+function groups / 327 lexical `unsafe` occurrences reviewed; 4 string-only CSP test matches noted as false positives; IND-04 rows hardened; no other FFI defect confirmed (`docs/PHASE2_UNSAFE_LEDGER.md`) |
| Backend ledger | 265 non-spike Rust files across 33 directories, 43,662 lines assigned and reviewed (`docs/PHASE2_BACKEND_LEDGER.md`) |
| Mutation testing | `policy.rs` scoped run: 3/20 caught before, **20/20 caught** after 5 added regression tests (no production policy change) |
| Dependency audit | 3 RustSec vulnerabilities + 4 yanked crates + 1 unmaintained warning before; `serde_json` 1.0.157, `serde*` 1.0.230, `pin-project-lite` 0.2.19; direct `chrono` removed from launcher-ui. Final `cargo audit` exit 0: **0 vulnerabilities**, 1 visible allowed `chrono 0.4.45` unmaintained warning (lockfile-only, absent from resolved tree); `cargo deny check` exit 0 with `ignore = []` |
| Rust tests | **409 passed, 0 failed, 0 ignored** (up from 398: +5 policy, +1 process-probe parser, +1 local year-month, +4 provider/API) |
| JS tests | **64 passed, 0 failed** (+4 hero-media consumer tests; spin guard tests expanded); 20 non-vendored UI JS files pass `node --check` |
| Provider API tests | **4 passed, 0 failed** using real `UreqTransport` against an in-process loopback HTTP server + cross-game resolver/cache isolation |
| Native E2E (Windows GUI) | Real Release executable tested via WebdriverIO/WebView2: **9/9 smoke + 5/5 expanded passing**; exact binary SHA256 `AB86273D...B686A4`; isolated profile, real `%APPDATA%\RadialLauncher` unchanged |
| Semgrep | 1.189.0, exit 0, 499 paths scanned, 1 result at `hero_adapter.js:94` triaged false positive (origin checked via `event.source`, only CSS class toggled) |
| Not verified | No Windows VM; destructive installer compilation/execution, live Guard SCM/ETW/admin run, live provider network/API keys, real game launch, and human manual QA were not performed |

## Phase 2 Findings and Fixes

Line numbers refer to the fixed tree at `9ceba36`.

| ID | Component | File:Line | Issue / root cause | Fix and evidence | Regression tests / verification |
|---|---|---|---|---|---|
| IND-02 (completion) | Wheel spin / pointer interaction | `crates/launcher-ui/ui/modules/state.js:35,135-136`; `spin.js:56,116,124-125,134`; `navigation.js:139`; `wheel-render.js:115,235-238,251-254,259-261,272-275,284-285`; `wheel-franchise.js:73-74,82-83,109-110` | Phase 1 gated hover/leave/click/pointermove/franchise hover, but slice `contextmenu`, SVG `mouseleave`, franchise popout `mouseleave`/`click`, and reentrant `surpriseMe()` could still act during a spin. | Routed all remaining paths through `wheelInteractionEnabled()`; `surpriseMe()` returns early while `state.spinInProgress`; expanded behavior tests cover pending backend, settle/resume, rejection cleanup, and audio-fade failure cleanup. | `tools/test-spin-hover-guard.mjs` (3 tests at L159, L171, L294); expanded E2E spin pointer sweep (`expanded.spec.js:126-183`) |
| IND-04 | Guard service unsafe FFI / shutdown | `crates/guard-service/src/actuators/services/config.rs:32-50`; `actuators/services/query.rs:90-121`; `telemetry/probes.rs:106-110,162-184`; `telemetry/process_probe.rs:104-137,173-239,264-291`; `main.rs:55-58,62-75,136-144,246-248,277-285`; `shutdown.rs:9-20` | (1) `QueryServiceConfigW`, `EnumDependentServicesW`, and `IcmpSendEcho` used byte-sized `Vec<u8>` allocations/lengths for typed Win32 structures (potential misalignment); `EnumServicesStatusExW` and `EnumDependentServicesW` built typed slices from returned entry counts without clamping them to buffer capacity (potential out-of-bounds read). (2) `NtQueryInformationProcess` command-line parsing dereferenced a remote `UNICODE_STRING.Buffer` pointer without verifying even/non-zero/bounded length, alignment, or checked buffer bounds. (3) The service control handler could call `SetEvent(stop_event)` concurrently with `CloseHandle(stop_event)`, and the event could be closed even when the events pipe thread failed to join within the 10 s timeout. | Backing buffers for typed Win32 structs are now `Vec<u64>` word-aligned with byte lengths passed and returned entry counts clamped to capacity (plus `QUERY_SERVICE_CONFIGW` header-size check). `query_command_line` uses an aligned buffer, handles `STATUS_BUFFER_TOO_SMALL`, clamps requested size to 4-64 KiB, and parses the UTF-16 string from owned bytes after checked bounds/alignment/even-length validation. The control handler holds a shared `Mutex<bool>` `closed` flag while calling `SetEvent`, and both close paths hold it while calling `CloseHandle` and setting `closed` (preventing SetEvent-after-close); `join_with_timeout` returns success and `stop_event` is closed only after the events pipe thread joins (left open for process teardown on timeout). | New `unicode_string_extraction_rejects_out_of_bounds_and_misaligned_pointers` (`process_probe.rs:264`) covers valid, out-of-buffer, misaligned, and overflow cases; existing Guard service/agent/IPC tests pass. Live SCM start/stop not exercised (see Unverified Limits). |
| IND-05 | Media provider response validation / API tests | `crates/media/src/sources/igdb_mapper.rs:4,56,69,97-102`; `sources/steam.rs:34-36,103-104,215-225`; `sources/sgdb.rs:46-50,97-101`; `sources/endpoints.rs:9-30,33-46`; `resolver_run.rs:4-8` | Provider JSON was not consistently validated before URL construction: IGDB cover `image_id` was interpolated without the character validation applied to other images and empty/whitespace video IDs were accepted; Steam candidate AppIDs only filtered literal `"480"`/empty and movie URLs could be blank; SGDB accepted blank/whitespace image URLs. | IGDB image IDs (including cover) require non-empty ASCII alphanumeric/`_`/`-`; IGDB video IDs and Steam movie URLs are trimmed/filtered non-empty; Steam candidate AppIDs parse as positive `u64 != 480` and normalize; SGDB URLs trim/filter empty. Added crate-internal, test-only `ProviderEndpoints`: production `Default` retains the seven official HTTPS URLs; `for_mock_base` and `MediaResolver::with_endpoints` are `#[cfg(test)]` only, with no env/settings/frontend/CSP/ACL exposure. | `api_client_tests.rs` (3) + `api_client_resolver_tests.rs` (1), all 4 passing with real `UreqTransport` against loopback mock HTTP (200/redirect/MP4 fallback/header isolation, validation rejects, HTTP errors/malformed JSON/empty/unexpected types, timeouts/disconnects/default URLs unchanged, cross-game cache isolation); full provider tests in 409 Rust suite |
| IND-06 | Hero video URL / error recovery | `crates/launcher-ui/ui/modules/hero-media.js:114-118,152`; `ui/hero.html:907-910,993-1015,1097-1098,1170-1175,1194-1195,1272-1275,1323-1331` | A non-http(s) `VideoUrl` (e.g. `file:`) could reach the inside-iframe `<video>`/HLS path; failed MP4/HLS loads had no deterministic poster fallback; stale poster/HLS callbacks needed generation isolation. | Added `safeVideoUrl()` (YouTube type allowed; otherwise only `http://`/`https://`) and iframe-side revalidation; video `error` and fatal HLS `error` events fall back to poster, clearing URL/IDs, destroying HLS, pausing/removing `src`/`load()`, and hiding controls/player when no poster exists; generation guards reject stale poster/HLS callbacks; `stopVideo` clears video state and resets the element; new update clears prior video fields synchronously. | `tools/test-hero-media-consumer.mjs` 4 tests (L80, L89, L152, L179: URL allow/block, delayed/out-of-order/rejected responses, stale backdrop image completions, unsupported URL + video error + stopVideo cancellation); expanded E2E verifies `file:` URL suppression and broken MP4 fallback (`expanded.spec.js:185-233`) |

No launch-path, user-data schema, hero message name, CSP/ACL, or production provider endpoint was changed by these fixes. `docs/ENGINEERING_TOOLCHAIN_REPORT.md` carries only toolchain/dependency/test-harness changes from Phase 2; Phase 1 body is unchanged.

## Coverage Ledgers (Phase 2)

- **Unsafe ledger:** `docs/PHASE2_UNSAFE_LEDGER.md` - lexical inventory of all `unsafe` occurrences under `crates/` (52 files, 143 file+function groups, 327 occurrences; includes 4 string-only CSP matches in `command_manifest_tests.rs:195,200,220,225` explicitly recorded as false positives). Each group records purpose, invariants/preconditions, ownership/failure behavior, review status, and rationale or finding. All `unsafe` rows were reviewed against FFI preconditions; IND-04 rows were hardened in `fd0022e`; no other confirmed defect was found. This reproducible lexical inventory supersedes the Phase 1 approximate count of 312 `unsafe` blocks.
- **Backend ledger:** `docs/PHASE2_BACKEND_LEDGER.md` - complete assignment of all 265 non-spike Rust files across 33 directories (43,662 lines, including Phase 2 additions) to reviewed areas with findings, tests, and residual limits. Spike crates (`crates/spike*`) remain excluded as out-of-release-path inventory only. Coverage is static review + test/build evidence; live SCM/ETW/network paths are listed as limits below.

## Mutation Testing and Surviving-Mutant Mapping

`cargo-mutants 27.1.0` was scoped to `crates/core/src/guard/policy.rs` (`--profile release`, 120 s timeout). The first run caught 3 of 20 mutants and reported 17 missed. Five regression tests were added in `crates/core/src/guard/policy_plan_tests.rs` (wired by the test-only module declaration in `policy.rs:285-288`; **no production policy logic changed**). The second run tested 20 mutants and caught **20/20** in 8m (0 missed, 0 timeout, 0 unviable; baseline 31 s build + 1 s test).

All 17 previously surviving mutants map to the new tests:

| `policy.rs` v1 survivor line | Mutant(s) | Regression test covering it |
|---|---|---|
| L64 | `Display for PolicyError::fmt` -> `Ok(Default::default())` | `unknown_profile_formats_clear_error_message` (`policy_plan_tests.rs:5`) |
| L131 | `==` -> `!=` in `plan_services` | `service_dependent_enumeration_failure_skips_only_failed_services` (L21) |
| L158 | `plan_registry` body -> `()` | `registry_policies_from_catalog_are_planned` (L43) |
| L181 | replace `&&` with logical OR in `plan_suspends` | `unknown_suspend_app_warns_not_in_catalog_while_valid_suspend_is_planned` (L55) |
| L217 | `plan_throttles` body -> `()` | `throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence` (L82) |
| L218 | `exe_basename` -> `String::new()`; -> `"xyzzy".into()` (2 mutants) | `throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence` (L82) |
| L219 | delete `!` in `exe_basename` | `throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence` (L82) |
| L227 | delete `PlannedAction::SuspendApp { exe }` match arm | `throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence` (L82) |
| L235 | `<` -> `==`; `<` -> `>`; `<` -> `<=` (3 mutants) | `throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence` (L82) |
| L246 | `<` -> `==`; `<` -> `>`; `<` -> `<=` (3 mutants) | `throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence` (L82) |
| L261 | replace `&&` with logical OR; delete `!` (2 mutants) | `throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence` (L82) |

Evidence: `artifacts/phase2-mutants-policy.log` (git-ignored) and cargo-mutants output under `%TEMP%\radial-toolchain\mutants-policy-v2\mutants.out`.

## Dependency and Advisory Remediation

Pre-remediation audit (advisory DB 1,651 advisories, 494 crate dependencies) reported:

- 3 vulnerabilities in `serde_json 1.0.154`: `RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`, `RUSTSEC-2026-0659`.
- 4 yanked crates: `serde`/`serde_core`/`serde_derive 1.0.229` and `pin-project-lite 0.2.18`.
- 1 unmaintained warning: `chrono 0.4.45`, `RUSTSEC-2026-0543`.

Remediation in `dc482f5`:

- Upgraded `serde_json` to `1.0.157`, `serde`/`serde_core`/`serde_derive` to `1.0.230`, and `pin-project-lite` to `0.2.19` (`cargo tree -i serde_json --locked` shows `v1.0.157`).
- Removed the direct `chrono` dependency from `crates/launcher-ui/Cargo.toml`; `library_history.rs:42-45` now formats the local year-month using Win32 `GetLocalTime` with `Win32_System_SystemInformation`, covered by `local_year_month_formats_yyyy_mm` (`library_history.rs:109-110`).
- Added the reviewed `deny.toml` policy with `advisories.ignore = []` (no advisory ignores), an explicit permissive license allowlist, and denied unknown registries/git sources; duplicate versions are warnings, not suppressed.

Final state:

- `cargo audit` exit **0**, 0 vulnerabilities, 1 allowed warning (`chrono 0.4.45`, `RUSTSEC-2026-0543`), advisory DB 1,654, 494 dependencies scanned. `chrono` remains only as a `Cargo.lock` entry (optional dependency of `serde_with`/`tauri-utils`); `cargo tree -i chrono --target all -e features --locked` prints "nothing to print", so it is absent from every resolved feature graph. The residual warning is intentionally left visible, not ignored. A clean rerun (`artifacts/phase2-audit-final2.*`) completed after an earlier invocation logged two yanked-check registry timeouts; the final run has no timeout error.
- `cargo deny check` exit **0**: `advisories ok, bans ok, licenses ok, sources ok`, 27 duplicate-version warnings, 0 license/source/bans rejections.

## Provider API Client and Resolver Integration Tests

Command: `cargo test -p radial-media --release --locked api_client` -> exit **0**, **4 passed, 0 failed, 0 ignored** (`artifacts/phase2-api-tests-final.log`; also part of the 409-test workspace run).

- `crates/media/src/api_client_tests.rs` (3 tests):
  - `real_ureq_clients_handle_200_redirects_mp4_fallback_and_header_isolation` (`L17`): real `UreqTransport` against loopback mock HTTP for Steam/IGDB/SGDB/Wikipedia; 200/redirect, MP4 fallback, validation rejects (zero/`"0480"`/duplicate Steam candidates, malformed IGDB cover, empty SGDB URL, trimmed video IDs), and no provider credential leakage to Steam/Wikipedia.
  - `real_ureq_clients_handle_http_errors_malformed_json_empty_and_unexpected_types` (`L160`): HTTP error statuses, malformed JSON, empty bodies, and unexpected JSON types produce classified failures rather than panics/corrupt media.
  - `real_ureq_transport_handles_timeouts_and_disconnects_and_default_endpoints_unchanged` (`L245`): read timeout and disconnect handling, fallback to Local, and production default HTTPS provider URLs unchanged.
- `crates/media/src/api_client_resolver_tests.rs` (1 test):
  - `real_resolver_isolates_provider_responses_and_cache_between_games` (`L9`): two games resolved through the real resolver against loopback mock responses remain isolated in response fields and cache entries (`111`/`222`).
- `api_client_support.rs` provides the loopback `TcpListener` mock and captures requests; no live network calls or real API keys were used. The endpoint override hook is `#[cfg(test)]` only and unreachable from production settings/env/frontend.

## Native Windows E2E (Release Executable)

Final E2E ran on Windows 11 against the Release binary built from source SHA `9ceba36b0e372bf0cfd38218c69cc50e328253a0`:

| Property | Value |
|---|---|
| Binary | `target\release\launcher-ui.exe` |
| Size / mtime | 15,500,288 bytes; `2026-12-17T08:20:28.8282308+02:00` |
| SHA256 | `AB86273DF16E7ABBE36375171303F5D433B0EAFDCA48107A93B27CD4F0B686A4` |
| Build | `cargo clean -p launcher-ui --release` then `cargo build --workspace --release --locked` exit 0 in 5m 22s (`artifacts/phase2-build-final.log`) |
| Test runner | portable Node v22.24.0 / npm 10.9.9; WebdriverIO 10.2.0; `@wdio/tauri-service` 1.5.1; tauri-driver 2.2.0; msedgedriver 159.0.4402.55 auto-downloaded; WebView2 159.0.4402.55 |
| Smoke | `npm run test:e2e:smoke` exit 0 -> **9 passing** (11.7 s; 1 spec file passed/18 s); log `artifacts/phase2-e2e-smoke-final.log` |
| Expanded | `npm run test:e2e:expanded` exit 0 -> **5 passing** (19.7 s; 1 spec file passed/22 s); log `artifacts/phase2-e2e-expanded-final.log` |

The two spec groups run as **separate WebdriverIO sessions** (`npm run test:e2e` chains smoke then expanded; `wdio.conf.js` rejects multi-spec single-session runs). Each session resets an isolated disposable profile under `%TEMP%\radial-launcher-e2e-profile` before the app spawns; the expanded session seeds neutral fixture games with non-existent placeholder targets, a deterministic startup wheel (`RADIAL_LAUNCHER_STARTUP_TARGET`), and `MediaProxyUrl` pointing to the local Python stdlib mock at `http://127.0.0.1:18791`. No production endpoints or real user data are touched.

Expanded coverage (`tests/e2e/specs/expanded.spec.js`, 5 tests):

1. Pinned game leads and wheel order survives Cards filtering/sorting + empty-state clear (IND-01).
2. Synthetic Timeline, Wrapped, and Gamble wheels open and return via Escape.
3. Real pointer sweep during spin (hover/leave/left-click/right-click) does not open the item menu; after settle, right-click opens it normally (IND-02).
4. Rapid game switching + Fix Match modal + `heroFrame` unsafe `file:` URL suppression and broken MP4 fallback (`expanded.spec.js:185-233`) (IND-06).
5. Audio mute persistence across Settings reopen, Guard/Launcher tab switch + resize stress, document complete, and **zero fatal frontend errors** (`window.__e2eErrors` empty).

Isolation and cleanliness evidence:

- Real `%APPDATA%\RadialLauncher` mtime before/after: unchanged `2026-12-15T20:43:56.8355414+02:00`; the harness records the mtime and fails if it changes.
- After runs: 0 listeners on port 18791, no `launcher-ui` process left; no real game launches (fixture targets are non-existent paths under `C:\RadialE2EFixture`).
- Git-ignored screenshots under `tests/e2e/screenshots/` were refreshed at 08:28-08:29 local: `01-startup-wheel.png` through `08-final-healthy.png`; 11 earlier iteration `failure-*.png` captures remain ignored/preserved. Screenshots/logs/node_modules are not tracked.
- E2E logs contain non-fatal WDIO/tauri-service diagnostics (`patchBrowserExecute` stack traces and `Direct eval HTTP error: 404 Not Found` window-state warnings); all tests and both suites still exited 0 and passed. No claim is made that logs are warning-free.

## Windows GUI and Manual Verification Status

- **Executed:** automated native Windows 11 GUI runs through WebdriverIO/tauri-driver/WebView2 against the real Release executable, including real pointer actions, keyboard shortcuts, window resizing, iframe hero checks, screenshots, and frontend error capture. This partially closes the Phase 1 "no real-shell" gap for the covered flows.
- **Not executed:** no human/manual QA session was performed; destructive installer scenarios, live Guard service/agent service-control runs, live provider network calls, and real game launches were not run. No result in this report should be read as manual QA sign-off.

## Phase 2 Verification Summary

All final verification commands were run on the code tree at `9ceba36b0e372bf0cfd38218c69cc50e328253a0`; the subsequent commit adds only audit documentation.

| Command | Tool / version | Exit | Result / count | Evidence |
|---|---|---|---|---|
| `cargo fmt --all -- --check` | cargo 1.100.0 | 0 | No diffs | `artifacts/phase2-fmt-final.log` (empty) |
| `cargo clippy --workspace --all-targets --release -- -D warnings` | rustc/cargo 1.100.0 | 0 | Pass, `Finished release profile in 18.45s`, 0 warnings | `artifacts/phase2-clippy-final.log` |
| `cargo test --workspace --release --locked` | rustc/cargo 1.100.0 | 0 | **409 passed, 0 failed, 0 ignored** (20 test-result lines) | `artifacts/phase2-test-final.log` |
| `cargo test -p radial-media --release --locked api_client` | rustc/cargo 1.100.0 | 0 | **4 passed, 0 failed, 0 ignored** | `artifacts/phase2-api-tests-final.log` |
| `cargo build --workspace --release --locked` (after `cargo clean -p launcher-ui --release`) | rustc/cargo 1.100.0 | 0 | Pass in 5m 22s; binary SHA256 `AB86273...B686A4` | `artifacts/phase2-build-final.log` |
| `cargo audit` | cargo-audit 0.23.0 | 0 | 494 deps; **0 vulnerabilities**; 1 allowed warning `chrono 0.4.45`; advisory DB 1,654 (clean rerun) | `artifacts/phase2-audit-final2.log` / `.stderr` |
| `cargo deny check` | cargo-deny 0.22.3 | 0 | `advisories ok, bans ok, licenses ok, sources ok`; 27 duplicate warnings; `ignore = []` | `artifacts/phase2-deny-final.log` |
| `node --test tools/test-*.mjs` | Node v22.24.0 / npm 10.9.9 | 0 | **64 passed, 0 failed, 0 skipped, 0 cancelled** | `artifacts/phase2-js-final.log` |
| `node --check` on all non-vendored UI JS | Node v22.24.0 | 0 | **20 files, 0 failures** | fresh run (39 PS1 / 20 JS checks) |
| PowerShell AST `Parser::ParseFile` on all tracked `.ps1` | PowerShell 5.1.26100.9818 | 0 | **39 files, 0 parse errors** | fresh run |
| `powershell -ExecutionPolicy Bypass -File .\tools\check-line-limits.ps1` | PowerShell 5.1.26100.9818 | 0 | PASS: all Rust/non-vendored JS under `crates/` <= 299 lines | `artifacts/phase2-line-limits-final.log` |
| `npm run test:e2e:smoke` | Node v22.24.0 / WDIO 10.2.0 | 0 | **9 passing** | `artifacts/phase2-e2e-smoke-final.log` |
| `npm run test:e2e:expanded` | Node v22.24.0 / WDIO 10.2.0 | 0 | **5 passing** | `artifacts/phase2-e2e-expanded-final.log` |
| Semgrep scan | Semgrep 1.189.0 | 0 | 499 paths scanned; 1 finding triaged false positive (`hero_adapter.js:94`) | `artifacts/semgrep-phase2-final.json` |
| Inno Setup compile (`ISCC.exe`) | not available | n/a | **Not executed** - installer compilation unverified | - |

Test-count growth: Rust 398 -> 409 (+5 policy, +1 process-probe Unicode validation, +1 Win32 `GetLocalTime` year-month formatting, +4 provider/API integration); JS 60 -> 64 (+4 hero-media consumer tests; spin guard suite expanded with fuller behavior assertions). Semgrep triage: `crates/launcher-ui/ui/hero_adapter.js:94` listens for `message` but line 98 rejects any message whose `event.source !== frame.contentWindow`, and lines 100-101 only toggle the boolean CSS class `video-fullscreen` when `data.type === "fullscreen"` and `data.value` is boolean; no suppression or production change was added.

## Unverified Limits and Residual Risk (Phase 2)

1. **No Windows VM / installer:** Inno Setup (`ISCC.exe`) is absent, so installer compilation was not executed; no installer/service install/ACLs/per-user shell keys were run. PowerShell scripts were only AST-parsed. Destructive installer behavior remains unverified.
2. **Live Guard service:** IND-04 hardening was verified by build, unit tests (including the new UNICODE_STRING bounds/alignment parser test), and static FFI review, but not by starting/stopping the installed service under SCM, ETW, admin/anti-cheat conditions, or with live game processes. Live Guard/adaptive calibration requires VM/approval per AGENTS.md (`PENDING_APPROVALS.md`).
3. **Live provider network:** No real API keys/providers were contacted; Steam/IGDB/SteamGridDB/Wikipedia behavior is verified only through real `UreqTransport` clients against loopback mock responses. External API changes, real rate limits, redirects/CDN behavior, and DPAPI credential flows remain unverified live.
4. **Real game launch / trusted-launch path:** E2E used non-existent fixture targets; no real game, Steam/Epic/etc. launcher, or trusted-launch record flow was launched.
5. **Human manual QA:** Automated WebdriverIO runs cover the listed native GUI flows, but no human visual/UX review, audio-device/voice/gamepad/tray/hotkey hardware checks, or multi-monitor/scaling checks were performed. Phase 1's manual Windows validation recommendation still applies.
6. **Residual dependency warning:** `chrono 0.4.45` remains flagged as unmaintained in `cargo audit` (`RUSTSEC-2026-0543`) as a lockfile-only optional entry absent from all resolved feature graphs; it is deliberately visible and not ignored. Future advisory-database updates may surface new advisories.
7. **FFI coverage limits:** The 143 unsafe file+function groups were reviewed against preconditions and bounds, but static review/unit tests are not formal proof and do not exercise every Windows API error path; 4 lexical CSP test matches are not actual unsafe code.

## Phase 2 Final Verdict

**READY FOR PR #6 REVIEW - NOT MERGED.** All Phase 2 code, test, dependency, documentation, mutation (20/20), provider API (4/4), and native Release E2E (9 smoke + 5 expanded) checks are green on this branch, with the real user profile untouched. Destructive installer/live Guard/service-control runs, live provider calls, real game launches, and human manual Windows QA remain unexecuted and must be accepted/completed on a suitable VM or manual session before merge/release where applicable.
