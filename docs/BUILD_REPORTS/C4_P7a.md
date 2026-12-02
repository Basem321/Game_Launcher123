# C4 / P7a — Design Extraction & Standalone Preview (Visual Gate)

- **Status: LIVE-PENDING (HARD STOP)** — Extracted actual UI colors from C# sources into `assets/web/theme.css` and built standalone browser-ready `assets/web/preview.html`. Stopping at the P7a visual gate for user comparison against the running application before starting P7b (Tauri).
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
| `assets/web/preview.html` | LIVE-PENDING | Standalone browser preview covering 8-slice wheel, Guard pill, Guard settings tab, Dry-Run dialog, and Telemetry screen; awaits user visual comparison. |

## Decisions used

- **P7a Design Rule**: `UITheme.cs` contains layout metrics only; all CSS colors were extracted from `WheelView.cs`, `RadialWindow.cs`, `SettingsDialog.cs`, and `hero.html`.

## Approvals requested

None (no elevated command). User visual approval of `assets/web/preview.html` is required before P7b.

## Risks

1. Visual fidelity between `preview.html` and the WPF `WheelView` rendering requires user eye comparison before Tauri `launcher-ui` implementation.

## Next entry condition

**HARD STOP (P7a Visual Gate)**: User opens `assets/web/preview.html` in a browser, compares it with the running C# launcher, and confirms or sends color/layout adjustments before P7b begins.
