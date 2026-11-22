# Mascot overlay spike — Stages A, B, and C0

- Stage A proved transparent composition, visible wheel slices beneath the mascot,
  pointer hover through the overlay, local Three.js 0.186.1 assets, and WebGL failure
  fallback. The earlier 143.8 FPS and 83→559 MiB process snapshot were the unoptimized
  baseline; the memory snapshot included the launcher's shared WebView2 workload.
- C0 caps rendering at 60 FPS using elapsed-time animation, caps pixel ratio at 1.5,
  disables antialiasing, and sizes the overlay to the wheel (520–576 DIP in measured
  layouts; 760 DIP only in the comparison profile). The latest run reported 59.9–60.1
  FPS and 3269 triangles.
- `--mascot-debug` enables the on-page FPS readout and diagnostic logging. Normal
  spike pages keep the readout hidden.
- The WebView2 environment instance and `%APPDATA%\RadialLauncher\WebView2` data
  folder matched between `HeroCardView` and the mascot. The mascot remains absent from
  the normal launcher path.
- The mascot does not delay `StartSpin`; the Stage B `NullMascotStage` is ready for a
  future integration, but no WPF spin choreography was added in C0.
- C0 interaction evidence is incomplete: Stage A hover passed. The app was kept
  hidden for this turn, and direct messages sent to its inactive HWND did not become
  WPF input events. Click, wheel-page, Escape, number-key, and typing behavior still
  need a visible/manual interaction test. The overlay is `Focusable=false`,
  `IsHitTestVisible=false`, and never calls `Focus()`.
- The robot is now at the wheel's left edge. `character.json` records
  `scale=0.48`, `yawDegrees=90`, and normalized reference position `x=-0.72, y=0`;
  earlier center-placement screenshots predate this tuning.
- Detailed C0 memory, startup, disposal, input, and publish results are in
  [MASCOT-C0.md](MASCOT-C0.md).
- Stage C remains unstarted pending review of the C0 results.
