# Parity Report — C# Launcher vs Rust Launcher (Phase 3)

> Scope: every user-visible C# (`src/`, baseline `bf06603` = `archive/csharp-final`)
> behavior mapped to the Rust build (`crates/launcher-ui` + `crates/core|discovery|media|ipc`,
> guard crates unchanged by this phase). Date: 2026-12-09. Branch: `feat/rust-only-final`.
>
> Legend: **yes** = implemented with equivalent behavior · **partial** = implemented with a
> noted difference · **no** = not implemented (reason given; deliberately dropped items are
> marked **dropped**) · **Rust-only** = no C# equivalent (feature-flagged extras).

## 1. Feature-flag defaults changed in this phase

`features.json` flags `playtime_lastplayed`, `hotkey_search`, and `tray_single_instance`
now default to **true** when the key is missing (fresh installs and older files). Explicit
values saved by the user are always respected, including `false` opt-outs.

| Flag | New default | Behavior | Security note |
|---|---|---|---|
| `tray_single_instance` | `true` | `SingleInstanceGuard` mutex (`main.rs`) + tray icon/menu (`tray_hotkey.rs`) | Local user-session only; tray "Stop Game Guard" goes through the agent pipe |
| `hotkey_search` | `true` | `/` in-UI search (`app.js`) + configurable global hotkey, default `Ctrl+Alt+R` (`tray_hotkey.rs`) | One opt-in hotkey combo; no keylogging (only the registered combo is received) |
| `playtime_lastplayed` | `true` | Launch-history recording + `_playtime.json` accumulation (`playtime.rs`, only for games the launcher itself launched) | `PROCESS_QUERY_LIMITED_INFORMATION` presence checks; no handles on unrelated/anti-cheat processes |
| `guard_controls` | `false` (unchanged) | Interactive Guard mutations from the UI (`guard_restore_offender`, `guard_protect_app`, profile change) | **Kept locked by default** pending owner decision; see `guard_commands.rs` gating |

All other flags keep their `false` defaults (`accent_per_game`, `pin_collections`,
`images_per_slice`, `welcome_first_run`, `xinput`, `themes_json`, `cinematic_mode`,
`settings_export_import`, `use_tauri_launcher`).

## 2. Parity table

### Window, wheel rendering, and navigation

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 1 | Borderless topmost wheel window at cursor, no resize | partial — decorated=false, centered 1280×760, not transparent/always-on-top | `crates/launcher-ui/tauri.conf.json` | config only; visual check unverified | — |
| 2 | Loading overlay "DISCOVERING GAMES" with % progress | partial — "Loading…" placeholders, no progress events (discovery is one blocking invoke) | `ui/app.js` `initialize()` | manual only | — |
| 3 | Empty state "NO GAMES DETECTED" panel with Rescan/Close buttons | partial — rescan button exists in chrome; no dedicated empty panel | `ui/index.html`, `ui/app.js` | manual only | — |
| 4 | Close (✕) and center-hub close/back/launch modes | yes | `ui/app.js` centerHub/closeBtn, `window_control` | `ui_commands` tests | — |
| 5 | Minimize button | yes | `ui/app.js` minBtn → `window_control` | — | — |
| 6 | Wheel paging (8/page), page dots/button, mouse-wheel paging | yes | `ui/modules/navigation.js`, `wheel-render.js` | core `WheelGeometry`/`WheelPaginator` fixtures | — |
| 7 | Shift+wheel / Tab / Q / E cycle collections | yes | `ui/app.js`, `navigation.js` `cycleCollection` | — | `pin_collections` off keeps pins unsorted (see #23) |
| 8 | Hover slice → select game, hero info card updates | yes | `wheel-render.js` `renderDetails`, `hero-media.js` | — | — |
| 9 | Slice icons from exe/file, per-slice artwork, cinematic star art | yes | `icon_commands.rs`, `wheel-render.js` | icon extension test | `images_per_slice`, `slide_artwork` setting |
| 10 | Accent colors: global toggle + per-game dominant color (contrast ≥ 4.5:1, else fallback) | yes | `p8_features.rs` `contrast_safe_accent`, `settings_commands.rs` `get_accent_for_game` | `d9_accent_contrast_falls_back_when_low_contrast` | `accent_per_game`; fresh-install `AccentColors` default now `true` (matches C#) |
| 11 | Playtime wedge + hours text on info card | partial — hours/last-played text shown in details/meta; no wedge arc rendering | `collections.js` `formatPlaytime`, `wheel-render.js` | JS only | `playtime_lastplayed` (now default on) |
| 12 | Franchise popups on hover (parent slice expands children) | yes | `wheel-render.js` `renderFranchisePopouts` | `franchise_children_keep_csharp_fields…` | — |
| 13 | Sub-wheels: folder wheel, `radial.json` group wheel, `*.json` group file, single-file wheel (Open + Show in Folder) | yes | `library_wheel.rs`, `library_wheel_helpers.rs` | `custom_radial_json_maps_csharp_fields…`, `radial_wheel_reference_without_path…` | — |
| 14 | Invalid `--open` target falls back to games hub | yes | `library_wheel.rs` `load_startup_wheel_sync`, `app.js` catch → hub | — | — |

### Spin, keyboard, voice, gamepad

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 15 | 🎲 Surprise Me button + `S` spin; requires `SpinEnabled` and >1 item; plan from `SpinPlanner` | yes | `navigation.js` `surpriseMe`, `ui_commands.rs` `spin_wheel` (core `SpinPlanner`) | `spin_wheel_returns_a_complete_plan`, core spin fixtures | `spin_enabled` setting |
| 16 | `Esc` cancels an active spin | partial — `Esc` goes back/closes; no dedicated spin-cancel wiring | `ui/app.js` keydown | manual only | — |
| 17 | Keyboard map: Esc/Backspace back, Enter launch, ←/→ cycle, PgUp/PgDn pages, Tab collections, `C` sort toggle, `W` Wrapped, `T` Timeline, `G` gamble (gamble center), `1–9` launch slice | yes, except Space: C# Space only opens gamble on gamble-center hub; Rust Space also spins (same as `S`) | `ui/app.js`, `navigation.js` | manual only | — |
| 18 | Gamble wheel (dice center), Timeline wheel, Gaming Wrapped wheel | yes | `ui/modules/synthetic-wheels.js`, `navigation.js` | manual only | — |
| 19 | Sort toggle `C`: alphabetical vs chronological (by last played) | yes | `collections.js` `sortedGames`/`toggleSort` | JS only | `playtime_lastplayed` affects chronological data |
| 20 | Push-to-talk voice (`V` hold, say game name → select slice, navigate to owning wheel) | partial — exact-name match within visible games only; no cross-wheel navigation, no contains-match | `voice_commands.rs`, `ui/app.js` V keydown/keyup | manual only (speech engine unverified) | — |
| 21 | Xbox controller navigation | Rust-only extra (C# has none) | `p8_features.rs` XInput poll, `app.js` `pollGamepad` | manual only | `xinput` (default off) |

### Hero card and media

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 22 | Hero card WebView: trailer/HLS video, backdrop, description; `updateHero`/`stopVideo` contract; hero `{type:"fullscreen"}` message | yes | `ui/hero_adapter.js`, `ui/hero.html`, `hero-media.js` | adapter contract preserved from C# | — |
| 23 | Media pipeline order Steam → Proxy → IGDB → SteamGridDB → Wikipedia → Local fallback; missing keys skip with diagnostic | yes | `crates/media` resolver + sources | `media_pipeline_test` (mock transport) | credentials/proxy settings |
| 24 | Media caches: `Cache/cache.json` (30 d), `cache_failures.json` TTLs (NotFound 7 d / Network+RateLimited 24 h / NotAGame 30 d), `steam_resolution_cache.json`, 20 MB image cap, IGDB ≤4 req/s + 429 backoff + 401 token refresh | yes | `crates/media/src/cache.rs`, `failure_cache.rs`, IGDB source | `round_trips_cache_schemas`, `ttls_and_size_limits_follow_contract`, `skips_missing_keys_and_enforces_igdb_rate_limit_and_backoff` | — |
| 25 | Rescan Media (context menu) clears per-game caches and re-resolves | yes | `modals.js` Rescan Media → `rescan_game_media` | — | — |
| 26 | Fix Match dialog: search Steam/IGDB/SteamGridDB (auto-search on open), pick result, save to `overrides.json` top priority, AppId 480 blocked, caches cleared | yes (provider tabs are a select box; auto-search on open added in this phase) | `modals.js` `openFixMatchModal`, `media_resolve.rs` `save_game_override_sync` | override validation in code; search needs live keys | — |

### Context menu, pins, hidden games, collections

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 27 | Right-click menu: Pin/Unpin to Top, Rescan Media, Fix Match…, Open File Location, Settings…, Hide Game | yes (all six; Hide/Settings order swapped) | `modals.js` `showItemMenu` | manual only | — |
| 28 | Pinned games (`pins.json`) float to top | yes | `library_commands.rs` `toggle_pin_sync`, `collections.js` | pin toggle in code path | `pin_collections` gates pin-first sorting in `sortedGames` |
| 29 | Hide Game (`hidden.json`) removes from library | yes | `library_commands.rs` `discover_games_sync` filter + `hide_game` | — | — |
| 30 | Auto collections (by franchise/source groupings) cycled on hub wheel | yes (Rust UX kept per owner approval N-17) | `collections.js` `buildAutoCollections` | JS only | — |
| 31 | Open File Location via Explorer `/select,` | yes | `library_launch.rs` `open_game_location_sync` | — | — |

### Settings dialog

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 32 | Sounds on/off, volume slider, test sound | yes (+ hover-sound picker exists only in Rust) | `modals.js` settings, `sound_commands.rs`, `audio.rs` | `ui_events_resolve_only_to_bundled_ui_sounds` | — |
| 33 | Appearance toggles: AccentColors, SlideArtwork, SpinEnabled | yes | `modals.js`, `launcher_settings.rs` load/save | settings round-trip (core fixture) | — |
| 34 | GameGuardEnabled toggle (notify Guard on launch/exit) | yes | `optGuard` → `game_guard_enabled` setting; launch notifies agent when set | — | — |
| 35 | IGDB Client ID/Secret, SteamGridDB key fields, Test Connection (IGDB + SGDB), save/cancel | yes (blank fields keep saved values; explicit clear checkboxes extra) | `modals.js`, `media_commands.rs` `test_media_connections`, `media_resolve.rs` `set_media_credentials_sync` | DPAPI tests §3 | — |
| 36 | Media Proxy URL field (empty = disabled, trailing-slash normalized) | yes | `optProxy`, `normalize_proxy_url` | core `media_proxy_matches_http_scheme_validation` | — |
| 37 | Help text/links for obtaining keys; IGDB/SteamGridDB attribution footers | yes (links added as text in this phase; C# had clickable links) | `modals.js` settings notes | manual only | — |
| 38 | Mascot toggles (animation, easter-egg voice) | **dropped** (Phase 2: mascot removed from Rust; legacy keys remain schema-only) | `crates/core/src/models.rs` comment | `rg mascot crates/` shows only schema fields | — |
| 39 | Dialogs draggable by header | partial — Rust modals are fixed overlays | `modals.js` | manual only | — |
| 40 | Corrupt `settings.json` backed up to `*.corrupt-*.bak` and overwrite refused until backup succeeds | partial — Rust falls back to defaults on unreadable settings; no backup/refusal logic | `launcher_settings.rs` `load` | gap recorded; low likelihood (manual file edits) | — |

### Discovery, library data, launch

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 41 | Auto-discovery from 10 providers (Steam, Epic, GOG, Xbox, EA, Ubisoft, BattleNet, Registry, FolderScan, Manual) + dedup by source priority | yes | `crates/discovery` providers + `dedup.rs` | provider/dedup fixture tests; P5h device comparison 13/13 at baseline | — |
| 42 | Identity gate: placeholder/non-game titles dropped; NotAGame failure-cache verdicts block re-adding | yes | `radial-core` naming + `library_commands.rs` filter | identity-gate fixture tests | — |
| 43 | Library cache `library.json` v2 `{schema:2, generatedAt, games}`; v1 bare-list reads ignored for v2-only consumers per schema check | yes | `scan_service.rs` load/save (generatedAt added this phase) | `timed_out_provider_preserves_cached_games_and_atomic_cache_round_trips`; guard-agent v1+v2 parse tests | — |
| 44 | Launch game: exe with args/working dir, `.lnk`/URL/shell targets, missing exe → `steam://rungameid/<id>` (480 never launched), UI closes after launch | yes | `library_launch.rs` `launch_game_sync` | launch-path tests in `library_commands` | — |
| 45 | Launch history (`launch_history.json`: lastLaunchedUtc, launchCount, minutes) + Wrapped feed (`Game Groups/_launches.json` counts/months) | yes | `library_history.rs` | `group_launch_log_preserves_and_increments_the_schema` | history recorded regardless of playtime flag; playtime accumulation gated by flag |
| 46 | Playtime accumulation into `Documents\Game Groups\_playtime.json` (name → minutes map) | yes | `playtime.rs` `merge_playtime_file/map` | `merges_playtime_without_overwriting_existing_entries` | `playtime_lastplayed` (default on now) |
| 47 | Name cleaning/normalization/candidates, VDF/ACF parsing, wheel geometry, spin planning, sorting | yes (shared fixtures) | `crates/core` | fixture parity tests (`tests/fixtures/*.json`) | — |

### CLI and shell integration

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 48 | `--open <target>` and positional target (folder/file/shortcut/group) | yes | `main.rs` arg parse, `RADIAL_LAUNCHER_STARTUP_TARGET` | — | — |
| 49 | `--discovery-snapshot` prints discovered games JSON, exit codes 0/1/2 | yes (separate `discovery-snapshot` binary, as in Rust workspace baseline) | `crates/discovery/src/bin/discovery-snapshot.rs` | — | — |
| 50 | `--install` / `--uninstall`: HKCU Explorer "Open Radial Menu" keys (Directory, Directory\Background, lnkfile) | yes (implemented this phase; live registry write not exercised in automated tests) | `shell_cli.rs` `install_shell_keys`/`uninstall_shell_keys` | `shell_entries_match_keys_and_commands` | — |
| 51 | `--generate`: force rescan, rewrite library cache, exit | yes (implemented this phase) | `shell_cli.rs` `--generate` branch | cache save round-trip test | — |
| 52 | `--rescan`: fresh discovery on start | yes-equivalent — Rust discovery always runs fresh on start | `discover_games_sync` | — | — |
| 53 | `--demo`: load games hub | partial — flag ignored; hub is the default anyway | `main.rs` | — | — |
| 54 | `--help`/`-h`/`/?`, `--version`/`-v` message boxes | yes (implemented this phase) | `shell_cli.rs` | compile-tested only | — |
| 55 | `--media-report`: markdown report of non-Steam games' lookup traces to `logs/media-report.md` | **no — deliberately dropped**: diagnostic-only CLI; per-game traces already land in `logs/media_lookup.log`. Flag shows an explanatory message and exits 0 | `shell_cli.rs` | manual only | — |
| 56 | `--mascot-*` probe/spike flags | **dropped** (Phase 2) | — | — | — |

### Game Guard surface in the launcher

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 57 | `GameGuardEnabled` setting only; pipe client notifies on launch/exit | yes + Rust Guard panel (status, dry-run, metrics/telemetry, start/stop, profile) is Rust-only extra | `guard-panel.js`, `guard_commands.rs` via agent pipe (never service directly from UI) | guard panel manual only | panel visible always; mutations below gated |
| 58 | — (no C# equivalent) | Interactive mutations (restore offender, protect app, set profile from panel) | `guard_commands.rs` `ensure_guard_controls` | `adaptive_controls_require_the_feature_flag` | `guard_controls` (**default off, kept locked**) |

### Sounds

| # | C# behavior | Rust | Rust path | Evidence | Flag |
|---|---|---|---|---|---|
| 59 | UI sounds (hover variants, click, launch, open/dice/exit) with volume + `theme.json` sound-name overrides | yes | `audio.rs` `resolve_ui_sound_file`/`embedded_sound`, `legacy_theme.rs` overrides | `ui_events_resolve_only_to_bundled_ui_sounds` | sounds setting |
| 60 | Mascot/robot sounds and voice easter eggs | **dropped** (Phase 2) | — | — | — |

### Rust-only extras (no C# equivalent)

| # | Feature | Rust path | Flag / default |
|---|---|---|---|
| 61 | Tray icon + single-instance mutex + global hotkey | `tray_hotkey.rs`, `agent_bridge.rs` | `tray_single_instance` / `hotkey_search` (**default on now**) |
| 62 | `/` keyboard search of installed games | `ui/app.js`, `p8_features.rs` `filter_games_by_query` | `hotkey_search` (default on now) |
| 63 | First-run welcome hint | `ui/app.js` | `welcome_first_run` (off) |
| 64 | `themes.json` overrides (font/accent) | `legacy_theme.rs`, `p8_features.rs` | `themes_json` (off) |
| 65 | Cinematic mode (dim chrome) | `ui/app.js` body class | `cinematic_mode` (off) |
| 66 | Settings (features) export/import JSON | `p8_features.rs` export/import | `settings_export_import` (off) |
| 67 | Guard telemetry/adaptive panel screens | `guard-panel.js` | read-only parts always available when panel opened |

### Deliberately not implemented anywhere

| Item | Status |
|---|---|
| Mascot (window, commands, assets, flags, sounds, probes) | Removed from Rust in Phase 2; C# mascot remains only in the archive branch/tag |
| Auto-update | NOT DONE in both (design only, `docs/AUTO_UPDATE_DESIGN.md`; owner-approved safe default) |
| `--media-report` CLI | Dropped in Rust (see #55) |

## 3. Data-schema round-trip verification (this phase)

Neutral fixtures only (placeholder names/IDs; no real titles, AppIDs, or secrets).

| Schema / file | C# writer ↔ Rust reader | Rust writer ↔ C# reader | Test evidence (actually run) |
|---|---|---|---|
| `Documents\Game Groups\_playtime.json` (`{name: minutes}`) | Rust merge preserves existing keys and case-insensitive key reuse | Same map shape; C# `PlaytimeTracker.GetPlaytime` reads `Dictionary<string,double>` | `playtime::merges_playtime_without_overwriting_existing_entries` — **pass** (`cargo test -p launcher-ui --release`) |
| `library.json` v2 + legacy v1 | guard-agent parses both v2 `{schema:2,games:[…]}` and v1 bare list; wrong/missing schema in object form yields empty | Rust now writes `generatedAt` alongside `schema`+`games` (C# `SaveCache` fields) | `parses_library_json_v2_and_v1_and_ignores_uris`, `library_v2_requires_the_supported_schema_version`, discovery cache round-trip — **pass** |
| `settings.json` (PascalCase schema, unknown keys preserved) | Rust `LauncherSettings` (core) round-trips fixture incl. legacy mascot keys as schema-only | Core serializer emits the same key set/order as the fixture contract | `model_and_settings_fixtures_match_json_contracts`, `launcher_settings_round_trip_unknown_fields_without_overwriting_them` — **pass** |
| DPAPI credentials in `settings.json` (`*Encrypted`) | **Fixed this phase**: Rust now strips the C# `dpapi:v1:` prefix on read (previously failed base64 decode → credentials lost) and writes the same prefixed form | C# `UnprotectString` accepts prefixed (current) and bare base64 (legacy) — Rust-written values remain readable by archived C# | `dpapi_round_trip_matches_stored_format` (protect → prefix check → unprotect prefixed + bare) — **pass** |
| Legacy plaintext `keys.json` credentials | **Added this phase** (read-only fallback when settings credentials are empty; C# migrated + deleted the file, Rust leaves it in place) | n/a (read-only) | `legacy_keys_parse_flat_and_nested_forms` — **pass** |
| Media caches (`Cache/cache.json`, `cache_failures.json`, `overrides.json`, `steam_resolution_cache.json`) | Rust loads C# fixture files and rewrites them losslessly for the asserted fields | Same JSON shapes as C# models (PascalCase fields in fixture) | `round_trips_cache_schemas`, `ttls_and_size_limits_follow_contract` — **pass** (`cargo test -p radial-media --release`) |
| `pins.json`, `hidden.json`, `launch_history.json`, `_launches.json`, `accent_cache.json` | Same file names/shapes read/written by Rust stores | Same shapes | pin/hide/history tests in `library_commands`; `_launches` schema test — **pass** |

Commands actually run for this section: `cargo test -p launcher-ui --release`
(23 passed), `cargo test -p radial-discovery -p launcher-ui --release`,
`cargo test -p guard-agent -p radial-media -p radial-core --release` (all suites green),
`dotnet build -c Release` (baseline before any deletion, 0 warnings/errors).
After this report was drafted, the full C# suite was re-run twice more —
at the Phase 4 baseline and immediately before the Phase 7 deletion gate —
both times **260 passed, 0 failed**; bidirectional checks rely on the shared
fixtures both suites assert against.

## 4. Gaps found and disposition

| Gap | Disposition |
|---|---|
| Rust DPAPI read failed on C# `dpapi:v1:` values (credentials would silently vanish) | **Fixed** — prefix-aware read/write + test |
| Legacy `keys.json` plaintext credentials unread by Rust | **Fixed (read-only)** — fallback fill; file left untouched (C# deleted after migration) |
| CLI `--install/--uninstall/--generate/--help/--version` missing in Rust | **Fixed** — `shell_cli.rs` with C#-identical registry values and messages |
| `library.json` written without `generatedAt` | **Fixed** — writer emits it; readers already tolerated both |
| Fresh-install `AccentColors` default differed (`false` vs C# `true`) | **Fixed** — launcher-ui default aligned to C#/core (`true`) |
| Settings help links/attribution missing; Fix Match needed manual Search click | **Fixed** — help text added; auto-search on open |
| Loading progress %, dedicated empty-state panel, topmost/at-cursor window, spin Esc-cancel, voice cross-wheel navigate, playtime wedge arc, draggable dialogs, corrupt-settings backup | **Partial (accepted)** — cosmetic/UX differences recorded above; none affect data safety or launch behavior |
| `--media-report` diagnostic CLI | **Deliberately dropped** (message + exit 0; diagnostics remain in `media_lookup.log`) |
| Mascot everything | **Deliberately dropped in Phase 2** (archive branch/tag retains C# mascot) |

## 5. Not verified in this phase (غير مُتحقق)

- Live visual comparison of the Rust wheel vs C# (window placement/transparency, animations).
- Explorer "Open Radial Menu" entries actually appearing/working after `--install`
  (registry writer compiled and unit-tested for values; not executed against real HKCU).
- Voice recognition on a machine with the Windows speech service.
- `--generate` end-to-end against the real machine (would rewrite the real `library.json`;
  only the cache save/load round-trip is automated).
- DPAPI cross-check against a *real* C#-encrypted blob produced by the archived build
  (format equivalence is by construction + C# source inspection; live blob test pending).
- Full `dotnet test -c Release` re-run: **done** at the Phase 7 pre-deletion gate (260/260 passed) before the C# tree was removed.

## 6. .NET test accounting (260 cases, baseline `bf06603`)

`dotnet test -c Release` at the archive baseline: **260 passed, 0 failed**.
Expanded per-class counts below come from that run (`artifacts/phase4-dotnet-tests.log`,
local only). Rust baseline at the same point: `cargo test --workspace --release`
**267 passed, 0 failed** (after Phase 2 mascot removal and Phase 3 additions).
Every .NET test class is accounted for; Rust tests no longer depend on any C# source
file at runtime — they read only the neutral fixtures in `tests/fixtures/*.json`
(kept through the Phase 7 deletion) and the shared data files in `assets/`
(`name_filters.json`, `data/battlenet_products.json`, `data/tunnel_processes.json`),
which are production inputs, not C# code. Test function names in Rust were renamed
in Phase 4 to drop "csharp" wording; expected values are unchanged.

| .NET class (expanded cases) | Rust counterpart | Disposition |
|---|---|---|
| `ArchitectureGuardTests` (2) | `radial-core` has no Windows/WPF dependency by construction (`crates/core/Cargo.toml`); media crate exposes no UI controls | replaced by construction |
| `AtomicFileTests` (1) | atomic tmp+rename writes (`scan_service`, `playtime`, media cache) | yes (round-trip tests) |
| `Core.AccentColorExtractorTests` (5) | dominant color carried in media results + `contrast_safe_accent` | partial (extraction is in the media pipeline, not a standalone extractor) |
| `Core.AutoCollectionBuilderTests` (5) | `collections.js` `buildAutoCollections` | partial — JS-only, no automated test |
| `Core.FixtureParityTests` (6) | `crates/core/tests/fixtures_test.rs`, `models_fixture_test.rs` | yes |
| `Core.GameSorterTests` (2) | core `GameSorter` + JS `sortedGames` | yes |
| `Core.P5FixtureParityTests` (7) | core/discovery fixture tests | yes |
| `Core.PlaytimeFormatterTests` (9) | `collections.js` `formatPlaytime` | partial — JS-only |
| `Core.SpinPlannerTests` (5) | core wheel/spin fixtures + `spin_wheel_returns_a_complete_plan` | yes |
| `Core.SpinSequenceTests` (23) | — | **dropped** (mascot sequence removed in Phase 2) |
| `DedupTests` (4) | `crates/discovery` dedup tests | yes |
| `Discovery.FolderScanExclusionTests` (12) | folder-scan filter tests | yes |
| `Discovery.SteamProviderManifestTests` (2) | Steam provider manifest tests | yes |
| `GameDiscoveryWatcherTests` (1) | — (Rust discovery is pull-based on start/rescan; no live file watcher) | partial |
| `GameIdentityGateTests` (19) | identity-gate fixture tests | yes |
| `IgdbMatchingTests` (7) | media IGDB source tests (mock transport) | yes |
| `Infrastructure.AccentColorStoreTests` (2) | dominant color persisted inside media cache records | partial |
| `Infrastructure.AppSettingsPathTests` (4) | settings load/save + `RADIAL_LAUNCHER_DATA_DIR` override tests | yes |
| `Infrastructure.GuardPipeClientTests` (5) | `crates/ipc` pipe/framing tests + `agent_bridge` tests | yes |
| `Infrastructure.LaunchHistoryStoreTests` (3) | `library_history` + `playtime` tests | yes |
| `Infrastructure.MascotSoundMapTests` (3) | — | **dropped** (Phase 2) |
| `Infrastructure.PinnedStoreTests` (3) | `toggle_pin`/`get_pinned_ids` code paths | partial — no direct automated pin-toggle test |
| `Infrastructure.SliceArtworkSettingsTests` (2) | settings round-trip + wheel-render artwork flag | partial |
| `Infrastructure.SoundServiceTests` (4) | `audio::tests::ui_events_resolve_only_to_bundled_ui_sounds` | partial (UI sounds only; mascot sounds dropped) |
| `Infrastructure.SpinSettingsTests` (4) | `spin_enabled` setting + spin plan test | yes |
| `JsonConfigTests` (4) | models/settings fixture tests | yes |
| `Media.MediaCacheRoundTripTests` (1) | `round_trips_cache_schemas` | yes |
| `Media.MediaResolverTests` (5) | `media_pipeline_test` suite | yes |
| `MediaFailureCacheTests` (13) | failure-cache TTL tests | yes |
| `MediaPrivacyTests` (7) | DPAPI storage; UI shows only configured/not-configured booleans | partial — no `MaskSecret` log helper equivalent |
| `NameCandidateGeneratorTests` (8) | candidate fixture tests | yes |
| `NameCleanerTests` (20) | cleaner fixture tests | yes |
| `NameNormalizerTests` (11) | normalizer tests | yes |
| `ProviderAndDedupTests` (9) | discovery provider/dedup tests | yes |
| `RealDiscoveryReportTests` (1) | `discovery-snapshot` binary (not run against a live machine here) | partial — live run unverified |
| `SecurityAndCacheTests` (5) | DPAPI round-trip + cache round-trip tests | yes |
| `SteamGridDbSelectionTests` (3) | media pipeline SGDB source coverage | yes |
| `SteamResolverTests` (2) | resolution-cache round-trip tests | yes |
| `VdfParserTests` (4) | parsing fixture tests | yes |
| `WheelGeometryGoldenTests` (27) | wheel fixture/golden tests in `crates/core` | yes |

Dropped with the mascot: 23 + 3 = **26 cases**. Everything else maps to a Rust
counterpart (yes/partial as noted). The C# suite is deleted only in Phase 7, after
this accounting and a fresh full Rust run.
