# Mascot Stage C report

- The Surprise Me button starts the existing spin immediately; its first request prepares the overlay lazily and uses `NullMascotStage` until it is ready. The robot scene starts on a later press once the overlay is ready.
- A ready overlay runs Enter → Reach → Push on the Surprise Me button → WalkAway → Sit and watch. It waits until the selected game's hero card is updated, then waves and exits. No game launches automatically.
- Repeated Surprise Me clicks are ignored during a running scene, and pointer movement cannot cancel the spin. Escape still cancels it. The button pulses at the robot's push impact.
- Setup positions the robot from the actual button rectangle and wheel center. `character.json` records scale 0.48, yaw 90°, and the left-rim watch anchor at x=-1.0, y=0.52 wheel-radius units.
- `Mascot Animation` defaults on for old settings files; reduced motion, Energy Saver, WebGL failure, or a disabled setting selects the null stage.
- Latest hidden startup: environment 0 ms, WebView2 initialization 69 ms, navigation 2127 ms, modules 24 ms, renderer 65 ms, GLB 39 ms, JS ready 2744 ms.
- Rendering uses 60 FPS, DPR 1.5, antialias off; the earlier visible C0 run measured 59.9–60.1 FPS and 3269 triangles. Offscreen Windows runs throttle to ~1 FPS.
- C0 role memory peaked at +193 MiB and settled to +108 MiB by +10 s; the 20-scene Stage D run and current process measurements are in [MASCOT-D.md](MASCOT-D.md).
- No startup prewarm is used. A first press spins without waiting, then the ready stage is retained for up to 60 idle seconds.
- The hidden UI probe routed synthetic button, wheel, digit, S, typing, and Esc events with the overlay attached. It confirmed duplicate clicks were ignored and mouse movement did not cancel either the cold-start spin or a live mascot scene. Physical OS input delivery remains unverified because the launcher was kept offscreen and non-activating.
- The full hidden stage probe reached `Done`; the capture showed the push pose below the wheel, the sit pose at its left rim, then the wave pose before exit. Offscreen WebView2 is throttled to about 1 FPS, so the probe validates state order and resource cleanup rather than animation smoothness.
- The five older images below are C0 composites from the wheel-contact prototype and do not show the current button press path.

![Enter](screenshots/mascot-stage-enter.png)
![Push](screenshots/mascot-stage-push.png)
![Wait](screenshots/mascot-stage-wait.png)
![React](screenshots/mascot-stage-react.png)
![Exit](screenshots/mascot-stage-exit.png)
