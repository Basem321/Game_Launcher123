# Radial Cinematic Experience — Design & Performance Contract

Progressive 2.5D visual enhancement layer over the existing Tauri 2 / static
HTML+CSS+JS launcher UI. It is **not** a 3D engine and uses no WebGL, WebGPU,
Canvas particle systems, external animation libraries, or extra artwork fetches.

## 1. Existing Architecture Reused

- **Wide hero backdrop (`#gameBackdropA` / `#gameBackdropB`)**: owned solely by
  `modules/hero-media.js`. Preloading, `library_hero.jpg` upgrade/fallback,
  stale-request sequencing (`state.backdropRequest`), and designed fallbacks
  (`modules/hero-backdrop.js`) are unchanged. Crossfade timing is refined from
  `280 ms` to `400 ms` (`cubic-bezier(.22, 1, .36, 1)`).
- **Ambient glows (`.ambient-glow-left` / `.ambient-glow-bottom`)**: keep their
  existing static `filter: blur(48px)` (never animated) and add a clamped
  `±5 px` transform offset.
- **Cards View (`.game-tile`, `.tile-art`, `.tile-art-img`)**: keeps existing
  selection, lazy-loading (`IntersectionObserver`), artwork retry, and
  `translateY(-3px)` hover lift.
- **Theme & icon system**: all lighting uses live `--accent`,
  `--accent-bright`, and `--accent-glow` tokens (`#e11d48` / `#f43f5e` base).
  No new accent colors, fonts, or icons were added.

## 2. Scene Layering (Stacking Order)

All new decorative elements use `pointer-events: none` and `aria-hidden="true"`:

1. Base `body` background (`#08090d` / `#0d1016`).
2. `#gameBackdropA` / `#gameBackdropB` (`z-index: 0`).
3. `#cinematicVignette` (`z-index: 0`, `inset: -6px`) — soft vignette and
   restrained accent rim light; `::before` breathes opacity gently (`36 s`
   cycle, pure opacity).
4. `#cinematicParticles` (`z-index: 0`) — 6 fixed `<span>` motes (`1.5–2.5 px`,
   max opacity `0.24`, zero blur, zero `box-shadow`, `24–36 s`
   `transform`/`opacity` drift).
5. `.ambient-glow-left` / `.ambient-glow-bottom` (`z-index: 0`).
6. `body::after` grain texture (`z-index: 0`).
7. `.shell` (`z-index: 1`).
8. `.topbar` / `.statusbar` (`z-index: 20`).
9. `.advanced-overlay` (`z-index: 35`), `.modal-overlay` (`z-index: 40`),
   `.item-menu` (`z-index: 50`), `.dd-list` (`z-index: 80`).

## 3. 2.5D Parallax & Card Hover Limits

Managed by `crates/launcher-ui/ui/modules/cinematic-scene.js`:

| Element | Limit | Notes |
| --- | ---: | --- |
| `#gameBackdropA` / `#gameBackdropB` | `±4 px` X/Y | Composed with `--backdrop-base-scale` (`1.015` active, `1.12` `.is-blurred`, `1` static/reduced) so edges never gap |
| `.ambient-glow-left` / `.ambient-glow-bottom` | `±5 px` | Composed with existing `rotate(-24deg)` / `rotate(-8deg)` |
| `#cinematicVignette` / `#cinematicParticles` | `±2 px` | Decorative edge layers only |
| `#wheelSvg`, `#rightCard`, `.topbar`, `.statusbar` | `0 px` | Never tilted, rotated, or translated by pointer |
| `.game-tile:hover` | `±1.5°` X/Y | Composed with `translateY(-3px)`; single active tile only; temporary `will-change` via `data-tilting="1"` |
| `.game-tile:hover .tile-art-img` | `1.025×` scale | Clipped inside `.tile-art` (`overflow: hidden`) |

### Controller Guarantees

- One delegated passive `pointermove` listener on `document`.
- Throttled to ~30 updates/sec (`POINTER_MIN_INTERVAL_MS = 33`) with at most
  one pending `requestAnimationFrame` (zero idle RAF loop, zero `setInterval`).
- Disabled for touch/coarse pointers (`(hover: hover) and (pointer: fine)`),
  viewports `<= 760 px`, `document.hidden`, `prefers-reduced-motion: reduce`,
  and when `Cinematic effects` is off.
- Resets all offsets and tile tilts on `pointerleave`, window `blur`,
  `visibilitychange` (hidden), and opt-out toggle.
- Detached tiles are released immediately via `MutationObserver` on `#cardsGrid`.

## 4. Transitions & Micro-Interactions

- **Hero backdrop crossfade**: `400 ms` `cubic-bezier(.22, 1, .36, 1)`.
- **Wheel ↔ Cards switch**: `190 ms` opacity + `5 px` vertical settle on
  `.cards-view` / `.wheel-stage` only (`#rightCard` stays fixed).
- **Gaming Wrapped entry**: `220 ms` fade + `0.986 → 1` scale on `.wheel-wrap`
  only (triggered from existing `aria-current="page"` sync).
- **Details Panel selection response**: `420 ms` non-repeating opacity pulse on
  `.game-card::before` (zero movement/tilt/blur).
- **Buttons**: subtle `1.012–1.015×` hover scale and accent border glow on
  `.play-btn`, `.surprise-btn`, `.advanced-btn`, inactive nav/view pills.

## 5. User Control (`Cinematic effects`)

- Kept **separate** from `features.cinematic_mode` ("Dim launcher chrome").
- Stored as `CinematicEffects` in `settings.json` (`cinematicEffects` in IPC),
  defaulting to `true` for new and legacy settings files via field-scoped
  `LauncherSettings::save_fields` under `settings_tx::lock_settings_transaction()`.
- Toggling off immediately adds `body.cinematic-effects-off`, hides particles,
  stops ambient animations, and zeroes all parallax/tilt transforms without
  reloading artwork or rebuilding the UI.

## 6. Validation Status & Known Limitations

- **AUTO-TESTED**: `tools/test-cinematic-scene.mjs`,
  `tools/test-cinematic-performance.mjs`, full `tools/test-*.mjs` suite (160
  tests), `check-line-limits.ps1`, `check-committed-secrets.mjs`,
  `check-doc-links.mjs`, `cargo fmt --all -- --check`, and (from the prior
  implementation pass before JS-only cleanup fixes)
  `launcher_settings_tests::cinematic_effects_defaults_on_and_round_trips` /
  `cargo test -p launcher-ui --release` (204 passed) and
  `cargo clippy -p launcher-ui --all-targets -- -D warnings`.
- **Hardened in validation audit**: transient view/Wrapped/details RAFs and
  timeouts are now tracked and cancelled on `resetAll()`/`setEnabled(false)`/
  `hidden`/`destroy()`, `window.resize` clears offsets and tilt when shrinking
  to `<= 760 px`, and CSS explicitly zeroes `.game-backdrop`, `.ambient-glow-*`,
  `.cinematic-vignette`, and `.game-tile .tile-art::after` under
  `cinematic-effects-off`, `<= 760 px`, and `prefers-reduced-motion: reduce`.
- **LIVE-PENDING**: a fresh Release build, interactive WebView2 visual review
  across all target viewports (`1596×942`, `1440×900`, `1280×800`, `1024×768`,
  `980×768`, `760×844`, `390×844`), and live CPU/GPU/RAM/frame-time
  measurements (Effects OFF vs ON, 60 s idle soak) were deferred because free
  system RAM was `1.59–1.64 GB` (below the `3 GB` safety threshold) and the
  existing `target\release\launcher-ui.exe` (`2026-12-21 16:42:52`) predates
  these source changes.
- **Not claimed**: true 3D rendering, GPU-free compositing, or measured runtime
  frame-time improvements until captured in an interactive WebView2 run.
