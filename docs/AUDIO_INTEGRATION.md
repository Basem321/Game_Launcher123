# Audio Integration — Sound Pack V2 (delivery report)

Date: 2026-12-09 · Supplied assets integrated from
`RadialLauncher_SoundPack_v2.zip` (46 WAVs, 48 kHz/16-bit PCM, validated
individually: RIFF header, sample rate, channels, non-truncated sizes) and
`RadialLauncher_SoundGenerator_v2.py`. The generator, pack README, and asset
origin notes live in `docs/audio/` for development only — they are **not**
bundled into the executable and nothing executes Python at runtime.

## 1. Final directory structure

```
crates/launcher-ui/ui/sounds/v2/
  Wheel/          (6)  wheel_spin_start, wheel_spin_loop (loop),
                       wheel_sector_tick, wheel_spin_stop,
                       wheel_fast_spin, wheel_selection_snap
  Hover/          (4)  game_hover, ui_hover, button_hover, menu_item_hover
  Game/           (5)  game_select, game_launch, game_launch_success,
                       game_launch_failed, game_exit
  Navigation/     (7)  navigation_open/close/switch, panel_expand/collapse,
                       popup_open/close
  UI/             (7)  button_click, button_confirm, button_disabled,
                       toggle_on/off, slider_tick, settings_saved
  GameGuard/      (6)  guard_activate/deactivate/success/warning/error,
                       guard_scan (loop)
  Notifications/  (7)  notification_info/success/warning/error/update,
                       loading_start/complete
  System/         (4)  application_startup/shutdown, library_refresh/discovered
docs/audio/         generator source + pack README + ASSET_ORIGIN (dev only)
```

Assets are embedded into `launcher-ui.exe` via `include_bytes!`
(`crates/launcher-ui/src/audio_assets.rs`) — identical resolution in dev and
packaged builds, no working-directory or absolute-path assumptions, and the
Inno installer ships them inside the single exe. No per-file renormalization
is applied; the pack's category RMS targets are preserved.

## 2. Asset manifest (regenerated from the integrated files)
The following table was generated from the actual WAV binaries under

| Asset | Event | Category | Kind | Usage | Format | Duration | Size |
|---|---|---|---|---|---|---|---|
| `Game/game_exit.wav` | game_exit | Game | one-shot | mapped | 48000 Hz/16-bit/2ch | 0.39 s | 72.6 KB |
| `Game/game_launch.wav` | game_launch | Game | one-shot | mapped | 48000 Hz/16-bit/2ch | 0.48 s | 90.6 KB |
| `Game/game_launch_failed.wav` | game_launch_failed | Game | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.17 s | 16 KB |
| `Game/game_launch_success.wav` | game_launch_success | Game | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.27 s | 25 KB |
| `Game/game_select.wav` | game_select | Game | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.15 s | 14.4 KB |
| `GameGuard/guard_activate.wav` | guard_activate | GameGuard | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.35 s | 32.7 KB |
| `GameGuard/guard_deactivate.wav` | guard_deactivate | GameGuard | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.27 s | 25.4 KB |
| `GameGuard/guard_error.wav` | guard_error | GameGuard | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.25 s | 23.5 KB |
| `GameGuard/guard_scan.wav` | guard_scan | GameGuard | loop | mapped | 48000 Hz/16-bit/1ch | 1.13 s | 106 KB |
| `GameGuard/guard_success.wav` | guard_success | GameGuard | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.19 s | 18 KB |
| `GameGuard/guard_warning.wav` | guard_warning | GameGuard | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.22 s | 21.1 KB |
| `Hover/button_hover.wav` | button_hover | Hover | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.07 s | 6.2 KB |
| `Hover/game_hover.wav` | game_hover | Hover | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.08 s | 7.9 KB |
| `Hover/menu_item_hover.wav` | menu_item_hover | Hover | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.06 s | 5.3 KB |
| `Hover/ui_hover.wav` | ui_hover | Hover | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.06 s | 5.7 KB |
| `Navigation/navigation_close.wav` | navigation_close | Navigation | one-shot | intentionally unused | 48000 Hz/16-bit/1ch | 0.17 s | 16 KB |
| `Navigation/navigation_open.wav` | navigation_open | Navigation | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.19 s | 17.9 KB |
| `Navigation/navigation_switch.wav` | navigation_switch | Navigation | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.04 s | 3.8 KB |
| `Navigation/panel_collapse.wav` | panel_collapse | Navigation | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.2 s | 18.8 KB |
| `Navigation/panel_expand.wav` | panel_expand | Navigation | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.22 s | 20.7 KB |
| `Navigation/popup_close.wav` | popup_close | Navigation | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.09 s | 8.5 KB |
| `Navigation/popup_open.wav` | popup_open | Navigation | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.1 s | 9.9 KB |
| `Notifications/loading_complete.wav` | loading_complete | Notifications | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.17 s | 16.2 KB |
| `Notifications/loading_start.wav` | loading_start | Notifications | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.13 s | 12.2 KB |
| `Notifications/notification_error.wav` | notification_error | Notifications | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.18 s | 16.9 KB |
| `Notifications/notification_info.wav` | notification_info | Notifications | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.15 s | 14.4 KB |
| `Notifications/notification_success.wav` | notification_success | Notifications | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.19 s | 17.5 KB |
| `Notifications/notification_update.wav` | notification_update | Notifications | one-shot | intentionally unused | 48000 Hz/16-bit/1ch | 0.23 s | 21.7 KB |
| `Notifications/notification_warning.wav` | notification_warning | Notifications | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.18 s | 17.2 KB |
| `System/application_shutdown.wav` | application_shutdown | System | one-shot | mapped | 48000 Hz/16-bit/2ch | 0.49 s | 91.5 KB |
| `System/application_startup.wav` | application_startup | System | one-shot | mapped | 48000 Hz/16-bit/2ch | 0.77 s | 144.2 KB |
| `System/library_discovered.wav` | library_discovered | System | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.23 s | 21.7 KB |
| `System/library_refresh.wav` | library_refresh | System | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.29 s | 27.2 KB |
| `UI/button_click.wav` | button_click | UI | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.04 s | 3.6 KB |
| `UI/button_confirm.wav` | button_confirm | UI | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.14 s | 12.9 KB |
| `UI/button_disabled.wav` | button_disabled | UI | one-shot | intentionally unused | 48000 Hz/16-bit/1ch | 0.07 s | 6.6 KB |
| `UI/settings_saved.wav` | settings_saved | UI | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.17 s | 15.7 KB |
| `UI/slider_tick.wav` | slider_tick | UI | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.02 s | 1.7 KB |
| `UI/toggle_off.wav` | toggle_off | UI | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.03 s | 2.9 KB |
| `UI/toggle_on.wav` | toggle_on | UI | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.1 s | 9.9 KB |
| `Wheel/wheel_fast_spin.wav` | wheel_fast_spin | Wheel | one-shot | mapped | 48000 Hz/16-bit/2ch | 0.35 s | 65.1 KB |
| `Wheel/wheel_sector_tick.wav` | wheel_sector_tick | Wheel | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.03 s | 2.9 KB |
| `Wheel/wheel_selection_snap.wav` | wheel_selection_snap | Wheel | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.1 s | 9.6 KB |
| `Wheel/wheel_spin_loop.wav` | wheel_spin_loop | Wheel | loop | mapped | 48000 Hz/16-bit/2ch | 1.16 s | 216.6 KB |
| `Wheel/wheel_spin_start.wav` | wheel_spin_start | Wheel | one-shot | mapped | 48000 Hz/16-bit/2ch | 0.26 s | 49.7 KB |
| `Wheel/wheel_spin_stop.wav` | wheel_spin_stop | Wheel | one-shot | mapped | 48000 Hz/16-bit/1ch | 0.19 s | 17.9 KB |

## 3. Audio manager changes

One centralized Rust manager (`crates/launcher-ui/src/audio.rs` +
`audio_assets.rs`, rodio worker thread — no new dependencies, no duplicate
subsystem):

- `resolve_packaged_sound(event) -> (file, SoundCategory)` — the single
  event→asset map for all 46 sounds (loops included).
- One-shot playback through the existing sink queue, now with category
  volumes and once-only failure diagnostics (`eprintln` per missing asset;
  missing audio never blocks or crashes the UI).
- Named loops (`audio_loop_start/stop/speed` commands): exactly one instance
  per id (replacement on restart), `repeat_infinite()` on the seamless loop
  assets (no destructive fades applied to the files), `Sink::set_speed` for
  velocity tracking, and worker-side fade-out over a fixed 190 ms
  `Instant`-based window (`FADE_MS`) after which the sink is dropped — a loop
  cannot outlive its interaction. Fade completion is reported back through
  `audio_loop_fade_stop`, which resolves only on explicit worker
  acknowledgement (timeout/disconnect are errors, never silent success).
- `play_event()` lets backend-only triggers (tray exit, playtime-tracked
  game exit) play through the same effective-audio gate as JS events
  (settings + mute + legacy theme switch).
- Concurrency: hover sounds (60 ms), wheel sector ticks (40 ms), and slider
  ticks (80 ms) throttle independently, so hover/slider activity can never
  suppress a sector tick; notifications are one-shot and never stacked by
  loops; loops are mutually exclusive per id.

## 4. Volume settings

Existing `settings.json` schema extended (new keys merged on save, unknown
keys preserved, values clamped 0..1, existing user values untouched):

| Control | Key | Default |
|---|---|---|
| Sound effects on/off | `SoundsEnabled` (existing) | true |
| Mute all | `Muted` (new) | false |
| Master volume | `SoundVolume` (existing) | 0.7 |
| Interface volume (hover/buttons/nav/toggles/panels) | `UiVolume` | 1.0 |
| Wheel volume (spin/loop/ticks/stop/snap) | `WheelVolume` | 1.0 |
| Game volume (select/launch/exit) | `GameVolume` | 1.0 |
| Notification volume (guard/notifications/system) | `NotificationVolume` | 1.0 |
| Startup sound on/off | `StartupSoundEnabled` | true |

Effective volume = master × category, resolved at play time in Rust, so
slider changes apply immediately; persistence happens on the existing
Settings Save (no per-pixel writes). Legacy `theme.json` per-event sound
overrides still win for their event at the category volume (×0.6 legacy
headroom), and the theme master switch still gates everything.

## 5. Event-to-sound mapping (all real events)

| Sound | Real trigger |
|---|---|
| `wheel_spin_start` / `wheel_fast_spin` | Surprise-spin onset (`animateWheel`); fast variant when the computed spin duration < 1.8 s |
| `wheel_spin_loop` | Named loop for the whole rotation; rate follows angular velocity (below) |
| `wheel_sector_tick` | Each real sector boundary crossing while spinning (angle sampled through the same cubic-bezier easing as the CSS transition; ≥45 ms apart) |
| `wheel_spin_stop` | After the worker-confirmed 190 ms loop fade completes (skipped if the acknowledgement fails) |
| `wheel_selection_snap` | Spin settle (replaces select feedback for spins — never stacked with `game_select`) |
| `game_hover` | Pointer enters a *different* wheel slice (also the settings hover-sound select default); never on re-render, never commits |
| `ui_hover` | Selectable sector-hover alternative (settings select only) |
| `button_hover` | Delegated `pointerover` on nav pills/buttons (once per control enter) |
| `menu_item_hover` | Item-menu entries and franchise popout chips |
| `game_select` | Committed keyboard step-selection only (not hover, not spin landing) |
| `game_launch` | `launchGame` invocation |
| `game_launch_success` | `launch_game` invoke resolves |
| `game_launch_failed` | `launch_game` invoke throws |
| `game_exit` | Playtime tracker observes the launched process actually exit and records playtime |
| `navigation_open` | Sub-wheel open and synthetic wheel entry (Wrapped/Timeline/Gamble) |
| `navigation_close` | Reserved for back-navigation completion path (see note) |
| `navigation_switch` | Guard tab ↔ Guard tab switches; collection cycling |
| `panel_expand` / `panel_collapse` | Launcher → Guard panel, and back |
| `popup_open` / `popup_close` | Settings/Fix-Match modals and the item context menu (Save closes silently into `settings_saved`) |
| `button_click` | Page-next press (other press sounds are owned by the destination transitions to avoid doubles) |
| `button_confirm` | Stop Guard press |
| `button_disabled` | **Deliberately not wired**: disabled DOM buttons emit no click event to hook; asset kept mapped in Rust for completeness |
| `toggle_on` / `toggle_off` | Settings modal checkbox changes (after the user flips them) |
| `slider_tick` | Settings range/select `input` events (Rust-throttled 80 ms, independent of hover) |
| `settings_saved` | Settings save completes successfully (only then) |
| `guard_activate` / `guard_deactivate` | Status transitions observed by the Guard panel (first fetch only baselines; Stop button press plays deactivate on success) |
| `guard_scan` (loop) | Exactly while a Guard dry-run invoke is in flight; faded stop in `finally` |
| `guard_success` | Dry-run completes without warnings; restore/protect actions succeed |
| `guard_warning` | Dry-run returns warnings; status reports a newly pending rollback |
| `guard_error` | Guard invoke throws or returns an Error payload (JS-side 1.5 s repeat guard) |
| `notification_info` | More Info button; rescan completing with zero games |
| `notification_success` / `notification_warning` / `notification_error` | Media connection test outcomes (all-ok / partial / failed) |
| `notification_update` | **Deliberately not wired**: the app has no update system (auto-update is design-only) |
| `loading_start` / `loading_complete` | Initial library load in `initialize()` (after prefs, around discovery) |
| `application_startup` | Successful preferences load during startup (settings-gated, non-blocking) |
| `application_shutdown` | Window close buttons/Esc close path; tray Exit (best-effort, may truncate) |
| `library_refresh` | Rescan started |
| `library_discovered` | Rescan completed with ≥1 game |

Note on `navigation_close`: `goBackWheel` has no dedicated close sound today
because back-navigation already ends at the hub whose owning pill takes
`panel_collapse` (from Guard tabs) or silence (from within Launcher);
wiring it to every back step would double with those. It remains mapped in
Rust for a future dedicated back transition.

## 6. Wheel loop behavior and speed synchronization

`animateWheel` (Surprise Me) starts one `wheel` loop and samples the CSS
cubic-bezier(.12,.72,.18,1) progress per animation frame. Sector ticks fire
when `floor(angle / sectorAngle)` changes (throttled 45 ms); loop speed is
reported ≤ every 80 ms as `angularVelocity / 720°·s⁻¹` clamped 0.35–2.2
(Rust clamps 0.25–2.5). At completion the loop fades over 190 ms and the
frontend awaits the worker's fade acknowledgement (`audio_loop_fade_stop`)
before playing `wheel_spin_stop`; then the selection commits and
`wheel_selection_snap` plays. If the acknowledgement fails, the stop sound
is skipped, a best-effort immediate stop is issued, and the visual
transition still completes. Reduced-motion spins skip the loop entirely.
Hover changes never touch the loop.

## 7. Game Guard loop behavior

`guard_scan` starts before the dry-run invoke and stops (fade) in a
`finally`, covering success, error-response, and throw paths. Switching
tabs mid-refresh cannot stack instances (single id, replace-on-start), and
closing the app drops the worker with its sinks.

## 8. Old audio removal report

| Old asset/reference | Action | Reason |
|---|---|---|
| `ui/sounds/hover.wav`, `hover_1_soft_tick.wav`, `hover_2_glass_chime.wav`, `hover_3_star_whoosh.wav`, `hover_4_deep_pulse.wav` | **Removed** | Superseded by `Hover/*`; no remaining references (verified by repo grep) |
| `ui/sounds/click.wav`, `click_launch.wav` | **Removed** | Superseded by `UI/button_click.wav` and `Game/game_launch.wav` |
| Events `hover`, `hover_1..4`, `click`, `launch`, `open`, `dice`, `exit`, `spin_tick` | **Replaced** | JS call sites now emit V2 event names; Rust resolver no longer resolves legacy names (test asserts `hover.wav` does not resolve) |
| `resolve_ui_sound_file` + per-file scale factors (1.35/0.65…) | **Replaced** | `resolve_packaged_sound` with category volumes; pack RMS targets preserved, no per-file renormalization |
| Settings hover select values `hover*` | **Updated** | New values (`game_hover` default etc.); stale `localStorage` values fall back to `game_hover` |
| `LegacyUiTheme` per-event custom sound files | **Preserved** | User `theme.json` overrides still win per event; unrelated to bundled assets |
| Trailer/video audio (`hero.html` iframe) | **Preserved untouched** | Actual media playback, not UI SFX |
| In-game audio / game files | **Preserved untouched** | Not app assets; never read by the launcher audio path |

Post-deletion verification: repo grep for old filenames/event names returns
only the negative test assertion and the V2 paths.

## 9. Build and test results (actually run)

- Baseline before changes: `cargo test -p launcher-ui --release` — 23 passed.
- After Rust integration: `cargo test -p launcher-ui --release` — **25 passed**
  (new: all-46-events-resolve + category mapping + settings volume
  round-trip/clamp/mute tests).
- `cargo fmt --all -- --check`, `tools/check-line-limits.ps1` — clean
  (`audio.rs` split when the asset map outgrew 300 lines).
- Node `--check` on every modified JS module — OK.
- Browser runtime spy test (plain-browser load with a recording bridge stub):
  recorded sequence `panel_expand → navigation_switch →
  audio_loop_start(guard_scan) → audio_loop_stop(fade) → popup_open →
  slider_tick → popup_close → panel_collapse`, plus synthetic
  collections/wrapped pill activation. (A pre-fix run also exposed and led to
  fixes for a null-`uiTheme` `sfx()` crash and a MouseEvent-as-silent-flag
  bug in the modal close button.)
- Root exe rebuilt and smoke-launched (alive after 5 s) with the new assets
  embedded.

## 10. Blocked / unverified (غير مُتحقَّق)

- **Actually hearing** each sound through a device (levels, loop seamlessness
  in situ, speed tracking feel) — requires a live desktop run with speakers;
  only invoke-level wiring was verified headlessly.
- Full wheel-spin audio choreography with a populated library in the Tauri
  window (sector-tick audibility during fast spins) — code path verified by
  construction + spy recording of the guard loop; live spin unverified.
- Tray-exit shutdown sound truncation (best-effort by design).
- `button_disabled` and `notification_update` intentionally unwired (see §5);
  `navigation_close` reserved (see §5 note).
- Setup.exe packaging with the new assets is unchanged in kind (assets ride
  inside the exe) but a clean-machine install remains unverified (Inno Setup
  absent on this machine), as before.

## 11. Stabilization pass (2026-12-10, branch `fix/final-audio-ui-stabilization`)

- **Centralized gating (Fix A):** one `effective_audio()` snapshot
  (`SoundsEnabled && !Muted && LegacyUiTheme.sounds`) now gates
  `play_sound`, `play_event` (backend triggers), and `start_loop` alike;
  previously loops and backend sounds ignored the theme switch. Gate-matrix
  unit test covers every combination.
- **Live mute/volume (Fix B):** the worker keeps a `MixState` (audible,
  master, per-category) and recomputes every loop's gain each tick.
  `set_launcher_settings` pushes an `UpdateMix` after persisting, and every
  `start_loop` refreshes it first — muting or zeroing volumes silences
  running loops within one tick and also drops queued one-shots, without
  destroying loop state; unmuting never restarts an ended loop (ended loops
  are removed by their stop path). Fade multipliers are kept separate from
  base/category volumes, so fades never overwrite the stored mix.
- **Time-based fade + sequencing (Fix C):** fades are `Instant`-based
  (`FADE_MS = 190`, linear multiplier tested at 0/50%/100%/overrun) instead
  of the old per-iteration `*= 0.82`. New `audio_loop_fade_stop` command
  resolves only when the worker confirms the sink is dropped; the wheel
  sequence is now start → loop → ticks → awaited fade → `wheel_spin_stop`
  → commit → `wheel_selection_snap`, with a spin-in-progress guard against
  overlapping spin requests and reduced-motion skipping the loop entirely.
- **Independent throttles (Fix D):** hover (60 ms), wheel sector ticks
  (40 ms), and slider ticks (80 ms) have separate atomics; hover/slider can
  no longer suppress sector ticks. JS keeps its 45 ms sector-crossing
  dedupe against the same cubic-bezier angle the CSS transition renders.
- **Legacy theme compatibility (Fix E):** `open_sound` now also serves
  `navigation_open`; `dice_sound` also serves `wheel_spin_start` and
  `wheel_fast_spin` (legacy `open`/`dice` names still resolve). Relative
  paths resolve under `Game Groups`, absolute paths as-is, missing files
  fall back to the packaged asset, all under the same gates/volumes.
  Covered by unit tests with on-disk fixtures (absolute, relative, missing,
  no-root).
- **Cleanup:** `Robot_sounds/` (10 tracked robot WAVs, zero references in
  code/build/manifests) removed; history untouched. The §2 manifest above
  was regenerated from the actual binaries (path, event, category, kind,
  usage, format, duration, size). `button_disabled`, `notification_update`,
  and `navigation_close` remain intentionally unused for the reasons in §5.
- **Results:** `cargo test --workspace --release` 276 passed (6 new tests:
  gate matrix, zero-volume isolation, throttle independence, fade math,
  effective-volume composition, legacy theme mapping);
  `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo fmt --all -- --check` clean; line limits PASS; Node syntax checks
  OK; browser spy recording re-verified the
  `panel_expand → guard_scan loop start/stop → panel_collapse → popup_open
  → slider_tick → popup_close` sequence after the changes.

## 12. Fade acknowledgement hardening (2026-12-10)

Review found two reliability gaps in the stop path, both fixed:

- **Rust (`stop_loop_and_wait`)** previously discarded the acknowledgement
  result (`let _ = recv_timeout(...)`) and returned `Ok` on timeout or
  disconnect — a false success. It now goes through `await_fade_ack`:
  explicit worker confirmation is the only `Ok`; timeout and channel
  disconnection return descriptive errors. On either failure it issues a
  best-effort immediate (non-fading) stop for the same loop id and still
  returns the error — it never reports a stop the worker did not confirm.
  A nonexistent loop is acknowledged immediately by the worker. The 190 ms
  `Instant` fade is unchanged. Deterministic unit tests cover ack/timeout/
  disconnect without an audio device.
- **JavaScript:** `stopNamedLoopAndWait` no longer swallows errors with
  `.catch(() => {})`, and the `animateWheel` completion now runs inside
  `try/finally`: on fade failure it logs a diagnostic, issues the
  best-effort immediate stop, skips `wheel_spin_stop` (never faking a
  confirmed fade), and still commits the selection, renders the final
  state, plays the snap, releases `spinInProgress`, and resolves the
  animation promise. The successful sequence is unchanged.

Validation for this pass: `cargo test --workspace --release` 277 passed
(launcher-ui 32, including the new acknowledgement tests); clippy and fmt
clean; Node syntax checks pass on the modified modules; browser spy
recording re-verified the guard/nav/popup sequences after the changes.
Native-window spin choreography and real-device listening remain
NOT TESTED (see §10).
