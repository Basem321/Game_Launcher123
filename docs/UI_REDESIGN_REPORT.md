# UI/UX Redesign Report — Radial Launcher (Rust/Tauri)

Date: 2026-12-09 · Branch: `feat/rust-only-final` · Reference: supplied concept
image (`Radial Launcher_ Elden Ring Dashboard.png`, kept at repo root as a
design reference only — never shipped or displayed in the app) and the supplied
`RadialLauncher.ico`.

## 1. Summary

Presentation-layer redesign of the existing Rust/Tauri launcher. No backend,
discovery, media, Guard, IPC, persistence, or launch behavior changed.
Highlights:

- New application icon integrated into the executable, installer, shortcuts,
  and in-app brand mark.
- Premium dark identity from the brief: background `#08090D`, surfaces
  `#0D1016/#121720/#191F2A`, primary accent `#E11D48`, bright accent
  `#F43F5E`, text `#F5F7FA/#929BAA/#626D7C`; violet accents removed.
- Top navigation now matches the concept: Launcher, **Collections**,
  **Gaming Wrapped**, Guard Settings, Dry-Run Dialog, Telemetry — the two new
  pills wire to the pre-existing `cycleCollection`/`openWrapped` actions.
- Bottom status bar with real values only: games discovered, distinct
  provider sources connected, last successful scan time (in-session).
- Hero/details panel restyled: metadata chips (genre, source, playtime,
  last-played — only when the model provides them), **Play Game** primary
  action. No "Watch Trailer" button was added because trailers already play
  inside the existing hero frame when media provides a video; a dead button
  would violate the brief.
- **Dynamic Hero background behind the wheel** with strict artwork separation
  (details in §4) and separated hover/selection state (details in §5).

## 2. Files created / modified / removed

Created:

- `crates/launcher-ui/ui/brand-icon.png` — 256px PNG entry extracted from the
  supplied ICO (transparency preserved), used for the topbar brand mark and
  favicon.
- `crates/launcher-ui/ui/modules/wheel-franchise.js` — franchise popouts
  extracted verbatim from `wheel-render.js` (behavior unchanged; keeps the
  wheel renderer under the 300-line rule).
- `docs/UI_REDESIGN_REPORT.md` (this file).

Modified:

- `crates/launcher-ui/icons/icon.ico`, `assets/app.ico` — supplied icon.
- `installer/RadialSetup.iss` — `SetupIconFile`, `UninstallDisplayIcon`,
  shortcut `IconFilename`.
- `crates/launcher-ui/ui/index.html` — brand image + wordmark, favicon,
  Collections/Gaming Wrapped nav pills, Play Game label, status bar footer.
- `crates/launcher-ui/ui/styles.css` — palette, brand, nav, chips, status
  bar, backdrop transition 0.28s, card height vs footer, violet removal.
- `crates/launcher-ui/ui/app.js` — nav-action wiring (guarded so tab handling
  is unchanged), `libraryUpdatedAt`, displayed-game targets for Fix
  Match/More Info, number-key launch clears hover.
- `crates/launcher-ui/ui/modules/state.js` — `hoveredIndex`,
  `backdropRequest`, `preloadedHeroes`, `libraryUpdatedAt`,
  `displayedDetailsGame()`.
- `crates/launcher-ui/ui/modules/hero-media.js` — `heroBackdropUrl()` /
  `wheelCoverUrl()` strict-separation helpers; `setBackdrop` preloads with a
  stale-request token and dark fallback on error; media-arrival refresh uses
  the displayed game.
- `crates/launcher-ui/ui/modules/wheel-render.js` — hover preview (no commit),
  mouse-leave restore, click/right-click commit semantics, compact-cover-only
  slice images, Hero preloading, metadata chips, status-bar updates, accent
  default `#E11D48`.
- `crates/launcher-ui/ui/modules/navigation.js` — keyboard/page navigation
  clears hover; `launchSelected` launches the displayed game; rescan stamps
  `libraryUpdatedAt`.
- `crates/launcher-ui/ui/modules/modals.js` — Fix Match save targets the
  displayed game.
- `crates/launcher-ui/ui/modules/theme.js` — accent defaults `#E11D48`,
  `updateStatusBar()`.
- `crates/launcher-ui/src/p8_features.rs`, `crates/launcher-ui/src/library_wheel.rs`
  — accent fallback/startup accent `#E11D48` to match the new identity
  (user/theme overrides still win).

Removed: the supplied root-level `RadialLauncher.ico` copy (integrated into
the locations above; single source of truth). The concept PNG remains at the
repo root as an untracked design reference and is not shipped.

## 3. Icon integration

- `crates/launcher-ui/icons/icon.ico` = supplied ICO (16/32/48/64/128/256,
  32bpp PNG entries). `tauri-build` embeds it into `launcher-ui.exe` Windows
  resources (taskbar / Explorer / shortcut icon; the app uses borderless
  custom chrome, so there is no native title bar to icon).
- Verified: the average RGB of the icon extracted from the built
  `target\release\launcher-ui.exe` (74,29,41) exactly matches the supplied
  32px entry — before the forced build-script rerun it matched the old icon,
  after it matches the new one.
- Inno Setup: wizard icon (`SetupIconFile`), uninstall display icon
  (`{app}\launcher-ui.exe` resource), and Start-Menu shortcut icon all use the
  new icon. Setup.exe itself could not be compiled here (Inno Setup absent —
  see §8).

## 4. Dynamic Hero background (strict artwork separation)

- **Wheel slices** now render only compact artwork:
  `wheelCoverUrl(media) = CoverUrl || PosterUrl`. The previous
  `PosterUrl || HeroUrl || LocalHero` chain (which placed wide banners in
  sectors) is gone; games without compact art keep the existing exe-icon
  fallback inside the slice.
- **Backdrop behind the whole wheel** renders only wide Hero artwork:
  `heroBackdropUrl(media, localHero) = HeroUrl || LocalHeroPath`, with the
  existing IGDB `t_1080p` upgrade. No Hero → both crossfade layers go to
  opacity 0 (elegant dark background); the wheel image is never reused.
- The existing A/B double-layer crossfade stays (now 0.28s, within 180–300ms;
  disabled under `prefers-reduced-motion` by the existing global rule).
- `setBackdrop` preloads through `Image()` and applies only if its request
  token is still current (`state.backdropRequest`), so rapid sweeps cannot
  resurrect stale images; load errors fall back to dark and reset the cached
  URL for retry. Hero images are additionally preloaded per page when their
  media is already resolved (`state.preloadedHeroes` dedupes).
- The right-hand hero panel keeps its existing behavior (Hero → Poster →
  Cover → local) as a *panel*, separate from the backdrop rule.

## 5. Hover vs selection state

- `state.selected` remains the committed selection (keyboard arrows/number
  keys, page changes, spin result, context-menu target, slice click).
- `state.hoveredIndex` is transient preview state set on slice `mouseenter`
  and cleared on slice/wheel `mouseleave`, page changes, keyboard commits,
  spin completion, and rescan.
- `displayedDetailsGame()` resolves franchise child → hovered slice →
  selected slice. Details panel, backdrop, center hub, accent, and media
  requests all render the displayed game; Play/Fix/More Info also target the
  displayed game.
- Hover never launches and never commits: leaving the wheel restores the
  selected game's details/backdrop. Clicking a slice commits then launches
  (previous activation behavior); right-click commits then opens the menu
  (previous behavior). Franchise popouts follow the displayed parent and
  still preview/commit exactly as before.

## 6. Feature verification (checklist vs PARITY_REPORT)

Preserved and exercised by automated suites (unchanged code paths):
discovery (10 providers), naming/identity gate, dedup, library.json v2 cache,
media pipeline + caches/TTLs, Fix Match overrides, pins/hide, launch +
history/playtime, Guard IPC/policy/journal, DPAPI credentials, settings
round-trips, spin planner, keyboard map, voice/gamepad wiring (code paths
unchanged; live hardware/speech unverified).

Visually verified in an in-app browser tab (plain-browser load, no Tauri
bridge): new brand mark/wordmark, nav pills incl. Collections/Gaming Wrapped,
accent `#e11d48` applied, backdrop transition `0.28s`, Play Game label, status
bar rendering. The plain-browser load stops at initialization (no Tauri
bridge) — that is pre-existing behavior unrelated to this redesign.

## 7. Build and test results (actually run)

- Baseline before changes: `cargo test -p launcher-ui --release` — 23 passed.
- After redesign: `cargo test --workspace --release` — **268 passed, 0 failed**.
- `cargo clippy -p launcher-ui --all-targets -- -D warnings` — clean.
- `cargo fmt --all -- --check` — clean.
- `tools/check-line-limits.ps1` — PASS (all Rust/JS ≤ 299 lines).
- Node syntax check (`node --check` per file as ESM) — all 8 modified JS
  files OK.
- `cargo build -p launcher-ui --release` — succeeds; exe icon verified (§3).

## 8. Known limitations / unverified (غير مُتحقَّق)

- Live visual pass inside the real Tauri window with a populated library:
  hover crossfade feel, sector clipping with real covers, rapid-sweep stale
  protection, keyboard/gamepad preview parity, multiple window sizes —
  **unverified** (no populated-library GUI run in this environment; logic is
  covered by construction + syntax/DOM checks only).
- `Setup.exe` compile and clean-machine install: **unverified** (Inno Setup
  not installed here; `build.ps1` stages binaries and warns loudly).
- Voice recognition and Xbox controller live behavior unchanged but
  **unverified** on hardware in this environment.
- Games whose only artwork is a local hero file now show the exe icon in
  slices instead of the wide image (intentional strict-separation tradeoff).

## 9. Remaining work for a complete release

1. Install Inno Setup 6, run `.\build.ps1`, and smoke-test `dist\Setup.exe`
   (install → launch → uninstall, incl. journal-refusal path) on a clean VM.
2. Live visual QA pass in the Tauri app with a real library (hover sweeps,
   missing-hero games, keyboard-only navigation, gamepad nudges).
3. Update `docs/PARITY_REPORT.md` wheel-image rows if a future audit wants
   the stricter separation recorded there.

## 10. Post-release responsive fixes (user test feedback)

Reported from a live run at ~1280px: topbar overflow (Guard pill clipped),
the red active pill never moved to Collections/Gaming Wrapped, and opening a
synthetic wheel (Wrapped/Timeline) changed the wheel with no way back to the
base hub from the Launcher pill.

- **Active pill**: `markActiveNav()` in `app.js` moves `.active` across all
  pills (tabs and action pills); verified live: wrapped → collections →
  launcher → guard each take the pill exclusively. (Found and fixed along the
  way: `sfx()` threw on a null `uiTheme` in non-Tauri contexts before the
  handler ran — optional chaining + mark-before-sound ordering.)
- **Return to base**: the Launcher pill (and Esc from a Guard tab) now unwinds
  synthetic/sub-wheels via `goBackWheel()` and resets to the first
  auto-collection, so Launcher mode always shows the base wheel; backing out
  with Esc/Backspace/center-hub restores the Launcher pill. Re-clicking
  Gaming Wrapped while it is already showing does not stack a second wheel.
- **Responsive topbar**: nav pills scroll horizontally instead of overflowing
  (`min-width:0` + hidden scrollbar); brand wordmark hides ≤1400px; Dry-Run/
  Telemetry labels and the Guard pill text become icon-only ≤1240px; all nav
  labels icon-only ≤980px (existing rule).
- **Layout**: wheel stage grows to `min(100%, 58vh, 560px)`; ≤1240px shell
  columns shrink (`340px/430px` mins); slice-label stroke strengthened
  (3.4px) for legibility over artwork; game card max-height accounts for the
  status bar (`100vh - 168px`) so actions are never clipped behind it.

## 11. Stabilization runtime QA (2026-12-10)

- **Backdrop aspect gate:** the backdrop probe now rejects narrow images
  (aspect < 1.3) and falls back to dark instead of stretching a cover into
  the Hero role. `get_local_game_art` returns `Game Groups\Art\<label>.jpg`
  whose semantics are not verifiably wide, so it is now subject to the same
  gate; this machine has no such files (directory absent), so that path is
  **NOT TESTED** with real samples.
- **Tauri runtime:** release exe rebuilt and smoke-launched (alive after
  5 s, then stopped); embedded icon re-verified. Interactive hover sweeps,
  spin choreography, and multi-size layout checks inside the native window
  remain **NOT TESTED** here (no GUI automation for the native window in
  this environment); browser-bridge spy recordings verify the invoke-level
  wiring only and are not claimed as runtime tests.
- **Installer:** Inno Setup unavailable on this machine — `Setup.exe`
  build/install remains **BLOCKED** (staging evidence only, as before).

## 12. Primary navigation restoration (2026-12-19)

The historical top-bar pills described in §1/§10 (Launcher, Collections,
Gaming Wrapped, Guard, Dry-Run, Telemetry) are superseded by the current
two-destination primary navigation. Guard/Network Path controls remain inside
the collapsed-by-default **Advanced** dialog.

- **Structure:** centered `<nav class="primary-nav" aria-label="Primary navigation">`
  with exactly two `.primary-nav-link` buttons — **Library** (`library` icon,
  active by default) and **Gaming Wrapped** (`activity` icon). It uses a
  distinct class/attribute contract from Advanced's `.nav-tab`/`data-tab`
  tabs; no global `.nav-tab` selector is shared with primary navigation.
- **Library:** calls the existing `returnToBaseWheel()` to unwind nested wheel
  history and restore the base hub without changing the Wheel/Cards
  preference, selection, pins, filters, artwork caches, or settings.
- **Gaming Wrapped:** calls the existing `openWrapped()` implementation from
  `ui/modules/navigation.js` — same `get_play_history`/`get_imported_playtime`
  data, 12-item ordering, and synthetic-wheel behavior. No separate analytics
  dashboard or fabricated statistics were added. The empty-data message is
  preserved; repeated clicks are idempotent and a request sequence prevents
  stale async responses from replacing a newer context.
- **Active-state sync:** `ui/modules/primary-navigation.js` derives the active
  destination from `state.activeWheel` (only the synthetic `Gaming Wrapped`
  wheel activates Wrapped; Library, Cards, Random, and Timeline stay Library)
  and resynchronizes after clicks, `W`, Backspace/Escape, and back/hub
  navigation. Exactly one button is `.active` and carries
  `aria-current="page"`.
- **Responsive:** three-column topbar grid (`minmax(0,1fr) auto minmax(0,1fr)`)
  keeps the 52 px pill centered on desktop; ≤1240 px uses 42 px buttons; ≤980 px
  hides labels (icons 18 px, `aria-label`/`title` retained); ≤760 px keeps the
  sticky 68 px header with 38 px icon buttons and hides Advanced's visible
  label while retaining its accessible name; ≤600 px uses auto side columns so
  the brand, navigation, and window controls never overlap. No new global
  palette or accent color was introduced.
