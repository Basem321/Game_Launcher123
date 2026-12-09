# C4 / P7a — Design Extraction & Standalone Preview (Visual Gate)

- **Status: SUPERSEDED — P7a visual gate recorded as approved in `C4.md` §1.** Extracted actual UI colors from C# sources into `assets/web/theme.css` and built standalone browser-ready `assets/web/preview.html`. P7b (Tauri) was implemented after the gate; the live Tauri click-through check remains tracked in `LIVE_CHECKLIST.md` (P9-LIVE-03).
- **Commits:** start `12ae3aa`; end `<pending commit>`; branch `build/all-phases`.
- **Time:** 2026-12-02 12:04–12:08 Cairo.
- **Environment:** Windows 11 Home Single Language (build 26300); `rustc 1.100.0`; `cargo 1.100.0`; `.NET 10.0.115`.

## Files changed

- `assets/web/theme.css` (new, 57 lines — extracted from `WheelView.cs`, `RadialWindow.cs`, `SettingsDialog.cs`, `BackgroundTransitionManager.cs`, and `hero.html`)
- `assets/web/preview.html` (new, 209 lines — standalone interactive wheel, Guard pill, Guard settings tab, Dry-Run dialog, and Telemetry screen)
- `docs/BUILD_REPORTS/C4_P7a.md`

## Commands

| # | Command | Exit | Duration | First output lines / summary |
|---|---|---:|---:|---|
| 1 | `Select-String` color extraction across `WheelView.cs`, `RadialWindow.cs`, `SettingsDialog.cs`, `hero.html` | 0 | <1s | Extracted exact midnight slate wheel (`#12141B` / `#181C26` / `#191C25` / `#10131B`), `#A855F7` accent, `#F7E6C4` cream-gold title/star, and `#0E0B14` dialog/card surfaces. |

## Built items

| Item | Classification | Evidence |
|---|---|---|
| `assets/web/theme.css` | BUILT | Extracted directly from `WheelView.cs` (`neon` theme), `RadialWindow.cs`, `SettingsDialog.cs`, `BackgroundTransitionManager.cs`, and `hero.html`. |
| `assets/web/preview.html` | APPROVED (per `C4.md`) | Standalone browser preview covering 8-slice wheel, Guard pill, Guard settings tab, Dry-Run dialog, and Telemetry screen. |

## Decisions used

- **P7a Design Rule**: `UITheme.cs` contains layout metrics only; all CSS colors were extracted from `WheelView.cs`, `RadialWindow.cs`, `SettingsDialog.cs`, and `hero.html`.

## Approvals requested

None (no elevated command). The visual approval is recorded in `C4.md`; the live Tauri click-through check is still P9-LIVE-03.

## Risks

1. Visual fidelity between `preview.html` and the WPF `WheelView` rendering requires user eye comparison before Tauri `launcher-ui` implementation.

## Next entry condition

Completed: `C4.md` records the P7a gate as approved and documents the P7b implementation. The remaining live check is the Tauri transparent-window click-through in `LIVE_CHECKLIST.md` (P9-LIVE-03).
