# Mascot Stage C report

- The Surprise Me button now starts the existing spin immediately; the first request prepares the overlay lazily and uses `NullMascotStage` until it is ready.
- A ready overlay runs Enter → Reach → Push → WalkAway → Wait; wheel completion immediately reveals the selected game, then React → Exit runs. No game launches automatically.
- `Mascot Animation` defaults on for old settings files; reduced motion, Energy Saver, WebGL failure, or a disabled setting selects the null stage.
- Latest hidden startup: environment 0 ms, WebView2 initialization 69 ms, navigation 2127 ms, modules 24 ms, renderer 65 ms, GLB 39 ms, JS ready 2744 ms.
- Rendering uses 60 FPS, DPR 1.5, antialias off; the earlier visible C0 run measured 59.9–60.1 FPS and 3269 triangles. Offscreen Windows runs throttle to ~1 FPS.
- C0 role memory peaked at +193 MiB and settled to +108 MiB by +10 s; the 20-scene Stage D run and current process measurements are in [MASCOT-D.md](MASCOT-D.md).
- No startup prewarm is used. A first press spins without waiting, then the ready stage is retained for up to 60 idle seconds.
- The hidden UI probe routed synthetic button, wheel, digit, S, typing, and Esc events successfully with the overlay attached; physical OS input delivery remains unverified because the launcher was kept offscreen and non-activating.
- The five images below are composited canvas captures over the C0 wheel screenshot, not live full-window screenshots.

![Enter](screenshots/mascot-stage-enter.png)
![Push](screenshots/mascot-stage-push.png)
![Wait](screenshots/mascot-stage-wait.png)
![React](screenshots/mascot-stage-react.png)
![Exit](screenshots/mascot-stage-exit.png)
