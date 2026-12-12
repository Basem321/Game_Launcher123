# Library Cards View, Artwork System & Navigation Simplification — Report

Feature branch: `feature/library-cards-view-artwork`, based on the
verified remediation state `3d15f7f` (PR #4 branch
`fix/verified-audit-remediation`, which contains the trusted-launch
fix `9864c90`). `main` (`d9cf3ac`) was not modified; the remediation
branch was not modified.

## A. Architecture review (Phase 0, verified against source)

Read: `AGENTS.md`, `README.md`, `docs/ARCHITECTURE.md`,
`docs/BUGS_REPORT.md` (remediation status), `docs/SECRETS.md`,
`Cargo.toml` workspace layout. Source mapped in `crates/launcher-ui`
(`src/main.rs` handler list, `command_manifest.rs`,
`capabilities/default.json`, `tauri.conf.json` CSP/asset scope),
`ui/` (`index.html`, `app.js`, `modules/{state,navigation,
wheel-render,hero-media,collections,guard-panel,modals}.js`),
`crates/core/src/models.rs` (`DetectedGame`: Name/Source/LaunchTarget/
ExePath/SteamAppId/UniqueId — **no developer, no date-added field**),
`crates/media` (resolver Steam → Proxy → IGDB → SteamGridDB →
Wikipedia → Local; `MediaResult.CoverUrl/PosterUrl/HeroUrl`),
`launcher_settings.rs` (`settings.json` via locked atomic store),
`library_history.rs` + `playtime.rs` (launch_history.json:
lastLaunchedUtc + launchCount; `_playtime.json` lifetime minutes by
name — **no per-period session breakdown**).

Key reused mechanisms: shared selection state
(`state.page/selected` over `visibleGames`) driving the right-side
details panel via `renderDetails`/`updateHero`; `launchGame` →
trusted `launch_game` command; pin store (`toggle_pin`/`pins.json`);
auto-collections (`buildAutoCollections`/`applyAutoCollection`,
Tab/Q/E cycling); media resolver + `mediaCache`; Guard agent
commands (`guard_status`/`guard_dry_run`/`guard_metrics`) behind
`features.guard_controls`; DPAPI credential store
(`load_media_credentials`).

## B. UI changes

- **Navigation**: top bar now has only **Launcher** and **Guard**
  (Settings gear + Guard pill unchanged; pill opens Guard).
  Collections/Wrapped/Dry-Run/Telemetry top-level buttons removed.
- **Collections** moved into Launcher as `#collectionSelect`,
  populated from the existing auto-collection names and synced with
  Tab/Q/E cycling and pin changes via the existing apply logic.
- **Gaming Wrapped**: removed from navigation; implementation,
  history data and the `W` shortcut intentionally retained
  (hidden feature, still functional) so it can return as Insights.
- **Guard screen**: right panel gained Overview / Preview /
  Network sub-tabs mapping to the existing `guard_status` /
  `guard_dry_run` (genuine dry run, profile select) / `guard_metrics`
  commands. Disconnected agent states surface the existing explicit
  "agent is not connected" messaging; nothing is fabricated.
  `guard_controls` gating is unchanged.
- **Wheel/Cards switcher**: segmented control above the left
  column. Cards mode hides only `.wheel-stage`; the right details
  panel, video hero and actions are the same DOM/state in both
  modes. Mode persists as `DisplayMode` in `settings.json`
  (default `wheel`, unknown values normalize to `wheel`) with a
  localStorage fast-path mirror; backend value wins once loaded.
- **Cards View** (`ui/modules/cards.js`): responsive grid in the
  old wheel area only (container queries: 3/2/1 columns), independent
  vertical scroll, lazy artwork via IntersectionObserver. Card =
  portrait art, title, genre·source subtitle (no developer field
  exists in the model), lifetime playtime + last-played when
  recorded, pin badge, Play button (existing trusted launch),
  ⋯ menu. Click selects (updates right panel, no launch);
  right-click/⋯ opens the existing context menu (Pin/Unpin,
  Rescan Media, Fix Match, Open Location, Hide, Settings).
- **Search/sort/time**: real filters over library records
  (title/RawName/source/genre, case- and punctuation-insensitive),
  sorts Recently/Most/Least Played, Name A–Z/Z–A, Date Added
  (first-seen registry in localStorage, since no added-date field
  exists); time filter applies to last-played timestamps
  (Today/7d/30d) because per-period session playtime is not
  recorded anywhere — lifetime playtime is shown separately and
  never fabricated. Clear Search / Clear Filters and an empty
  state are provided. Filters compose with the collection
  selector; switching modes preserves the selected game (by
  identity) and never reloads discovery.

## C. Artwork system

Existing resolver media wins first (`CoverUrl`/`PosterUrl`, which
honors manual Fix Match overrides). New backend command
`get_card_artwork` (`crates/launcher-ui/src/artwork_commands.rs`,
registered in the shared manifest + narrow capability +
hero_adapter allowlist) fills gaps in order:

1. Official Steam vertical capsule
   `cdn.akamai.steamstatic.com/steam/apps/{id}/library_600x900.jpg`
   for numeric AppIDs (480 rejected numerically).
2. SteamGridDB API v2 `grids/game/{id}` (portrait near 2:3
   preferred) after an autocomplete search that must pass the
   normalized title-match gate; ambiguous matches are rejected.
   Uses the existing DPAPI/env credential store server-side only;
   no key appears in the WebView, and the app works without one.

Downloads are size-capped (20 MB), magic-byte validated
(JPEG/PNG/GIF/WebP), written atomically to
`%APPDATA%\RadialLauncher\artwork\<fnv1a(identity)>.<ext>` with a
JSON sidecar (provider, source URL, type, manual flag, fetch time).
Frontend dedupes in-flight requests and lazy-loads visible tiles;
failures fall back to the exe icon, then a designed placeholder
with the game initials. Asset-protocol scope gained exactly
`$APPDATA/RadialLauncher/artwork/**`; CSP and trusted launch are
unchanged. No IGDB-specific changes were needed (already in the
resolver pipeline) and no real-provider live test was performed
this session (see D).

## D. Testing (actually executed)

- `cargo test --workspace --release` — **330 passed, 0 failed**
  (includes 5 new tests: Steam capsule/AppID-480 rejection,
  image magic-byte validation, SGDB grid selection, cache-stem
  stability, DisplayMode persistence; plus manifest/CSP/capability
  agreement tests for the new command).
- `cargo clippy --workspace --all-targets --release -- -D warnings`
  — clean. `cargo fmt --all -- --check` — clean.
- JS syntax-checked with Node `vm.SourceTextModule` (app.js,
  cards.js, guard-panel.js, modals.js).
- `cargo build --workspace --release` — succeeds.
- Runtime smoke (temp `APPDATA`, seeded `DisplayMode:"cards"`):
  app launched, Cards View active on startup, Launcher+Guard nav
  only, wheel/cards switcher + collection select + search/sort/time
  controls rendered, right panel showed the selected game, 3/2-col
  responsive tiles with placeholders (test library has no
  SteamAppIDs and no SGDB key in the temp profile, so portrait
  downloads correctly produced no files rather than wrong art).
- `tools/check-line-limits.ps1` — all new/changed files comply;
  it still reports one **pre-existing** violation at base `3d15f7f`
  (`crates/discovery/src/providers/registry_provider.rs`, 301
  lines, verified identical on a clean base worktree; untouched
  by this feature).

Not tested: live Steam/SGDB downloads with real credentials,
Guard agent/service live states, game launching, and interactive
click-through of every control (headless session; GUI was only
smoke-launched briefly). Those need a manual Windows pass.

## E. GitHub delivery

Base `3d15f7f` → branch `feature/library-cards-view-artwork`.
Changed: launcher-ui settings/artwork backend, command manifest,
capability, Tauri asset scope, index/styles, new `cards.js`,
guard-panel sections, modals display-mode persistence, README.
No generated binaries, secrets, or user data committed. PR not
opened from this session (no `gh`); push the branch and target it
at `fix/verified-audit-remediation` until PR #4 merges, then
retarget to `main`. `main` and PR #4 untouched.
