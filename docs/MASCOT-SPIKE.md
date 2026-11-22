# Mascot overlay spike — Stage A

- Baseline: `dotnet build -c Release` clean; `dotnet test -c Release` 182/182.
- Model assets moved from `files.zip` into `assets/web/mascot/`; GLB unchanged.
- Transparency: pass; WPF wheel is visible around and beneath the transparent overlay. Screenshot: `screenshots/mascot-spike-final.png`.
- Pointer hover: pass; moving over the overlay highlights the underlying wheel slice. Screenshot: `screenshots/mascot-spike-hover.png`.
- Click-through: `IsHitTestVisible=false` is set; a mouse click was not directly injected in this environment.
- Rendering: 143.8 FPS measured, 3269 triangles; local Three.js 0.186.1.
- Startup: 3.7–4.6 s from control creation to `mascot.ready`; GLB load took 59–155 ms.
- Memory snapshot: all `msedgewebview2` processes were about 83.3 MiB before and 559.1 MiB during (+475.8 MiB); launcher process was about 326–366 MiB.
- Publish: single-file executable ran from a separate temp folder with copied mascot assets; executable size was 189,374,758 bytes.
- WebGL disabled: renderer error was logged, overlay hid, and wheel stayed visible without a crash. Screenshot: `screenshots/mascot-spike-webgl-disabled.png`.
- Tuning: `scale=0.48`, `yawDegrees=90`; robot is side-on and faces toward the wheel from its left edge.
- Microsoft notes composition-control graphics capture may reduce FPS and cannot display DRM-protected content.
- Stage B adds UI-independent `IMascotStage`, `ISpinWheel`, `NullMascotStage`,
  `SpinSequence`, and validated `CharacterDefinition` loading. The 22 new Core
  cases pass with the 182-test baseline (204/204 total). The sequence is not wired
  into the WPF spin path; Stage C0 interaction and resource measurements remain.
