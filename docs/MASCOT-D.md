# Mascot Stage D verification

- Hidden Stage D probe completed seven cancellation points and 20/20 full scenes (`Done`); total run time was 163 seconds and JS disposal took 17 ms.
- Offscreen WebView2 is OS-throttled to about 1 FPS, so that run verifies state transitions and disposal only. The earlier visible C0 run measured 59.9–60.1 FPS.
- Latest stress startup: environment 0 ms, WebView2 core 89 ms, navigation 2118 ms, five modules 26 ms, renderer 72 ms, GLB 52 ms, JS ready 2724 ms, first frame 1197 ms later (offscreen-throttled).
- In the same stress run, process-local memory was 181.3 MiB private at baseline, 249.1 active, 260.0 immediately disposed, and 255.6 at +10 seconds. JIT/runtime retention means this process metric did not return to baseline.
- Sampled average role totals were approximately 636 MiB private before the stage, 739 active, 679 after Dispose, and 677 at +10 seconds. These role samples are noisy and uneven at baseline/teardown; the controlled C0 run remains the primary peak estimate (+193 MiB peak, +108 MiB after 10 seconds).
- The renderer role averaged 132 MiB private at baseline, 156 active, and 106 after Dispose; its extra renderer process was released. The shared GPU process remained alive and variable.
- No launcher-owned WebView2 child process remained after the stress test. A later process listing found six WebView2 processes owned by Windows SearchHost; they were not launcher children or its profile.
- The hidden UI probe routed a wheel slice click to the existing launch interceptor, changed pages by wheel event, handled digit shortcuts, let typing pass through, and verified `S`, Escape, and rapid double Surprise Me. Spin began immediately on both clicks.
- Empty and one-item wheel guards passed. Resize/move and a simulated DPR 2 setup were sent; Three.js reported pixel ratio 1.5. Escape during a live scene, injected post-ready WebGL failure cleanup, and close during a scene passed.
- The launcher PID was not foreground in any of 119 samples during the final UI probe. Synthetic WPF routing is verified; physical mouse/keyboard input and a real display/DPI transition were intentionally not exercised.
- Forced WebGL disable, malformed JSON, and a missing clip each logged `mascot.error`, exited cleanly, and left the wheel process uncrashed.
- `character.json`: `scale=0.48`, `yawDegrees=90`, reference `x=-0.94, y=0`, left rim anchor; setup derives the actual contact and wait points from wheel geometry.
- `assets/web/mascot/lib` contains the license plus exactly five imported Three.js modules. The full mascot asset directory is 1,659,405 bytes; no extra modules were added for publish.
- Prewarm remains disabled. The first click spins on the existing wheel while WebView2 initializes; the ready overlay is released after 60 idle seconds.
- A clean clone at `87ed405` built with 0 warnings/errors, passed 207/207 tests, and remained clean. `build.ps1` produced a 27,890,961-byte single-file exe; from a separate temp folder containing only that exe and `assets`, all seven cancellation checks and one scene passed. The mascot `lib` folder shipped exactly six files: license plus five modules.
