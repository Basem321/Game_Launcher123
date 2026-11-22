# Mascot Stage C0 results

## Rendering and interaction

- The optimized spike ran at 59.9–60.1 FPS with 3269 triangles. Animation advances
  by elapsed time; the loop is capped at 60 FPS, pixel ratio at 1.5, and antialiasing
  is disabled. The overlay covered the wheel bounds (520–576 DIP in measured runs).
- The FPS readout is hidden by default and appears only with `--mascot-debug`. The
  same flag enables timing, focus, and input logs.
- Stage A's pointer-hover-through-overlay result remains a pass. Click, wheel-page,
  Esc, number-key, and typing behavior are unconfirmed: this turn kept the window
  hidden and non-activating. `SendMessage` calls to its inactive HWND did not become
  WPF routed input events. No game was launched and no user focus was taken.
- The overlay is `Focusable=false`, `IsHitTestVisible=false`, and has no `Focus()`
  call. WebView2 browser accelerator keys are disabled. No overlay focus event was
  logged in the hidden runs; this does not replace a real keyboard interaction test.

## Memory

The main comparison sampled one process before the overlay was created, while it was
active, and 10 seconds after normal Dispose. The launcher and its shared Hero WebView
stayed open throughout. Values are private bytes and working set, in MiB.

| Process group | Baseline private | Active private | Active delta | +10s private | +10s vs baseline |
|---|---:|---:|---:|---:|---:|
| Launcher | 128.4 | 202.4 | +74.0 | 202.3 | +73.9 |
| Browser | 39.1 | 41.6 | +2.5 | 41.5 | +2.4 |
| Renderer | 105.1 | 164.4 | +59.3 | 104.7 | -0.4 |
| GPU | 193.7 | 250.8 | +57.1 | 225.2 | +31.5 |
| Utility | 30.4 | 30.6 | +0.2 | 31.4 | +1.0 |
| **Total** | **496.7** | **689.8** | **+193.1** | **605.1** | **+108.4** |

- Working-set totals were 772.4 MiB at baseline, 989.8 MiB active (+217.4), and
  873.8 MiB at +10 seconds (+101.4). The temporary increase stayed below the
  proposed 250 MiB target. It did not return fully to baseline within 10 seconds;
  about 108 MiB private bytes remained, mostly in the launcher and shared GPU process.
- Renderer process count returned from two to one after Dispose. A no-overlay
  control run changed by only +0.6 MiB private bytes over the same five-second
  interval. Process snapshots still vary between launches, so the same-process
  comparison is the more useful estimate.
- Separate one-change-at-a-time WebView process snapshots (launcher excluded) were:

  | Profile | Private MiB | Working set MiB |
  |---|---:|---:|
  | Optimized default | 186.5 | 341.4 |
  | No 60 FPS cap | 196.0 | 373.1 |
  | No pixel-ratio cap | 188.9 | 377.4 |
  | Antialiasing on | 200.8 | 393.0 |
  | 760 DIP overlay | 201.8 | 378.0 |
  | All comparison costs enabled | 231.0 | 414.7 |

  These snapshots are noisy and not additive. They show the direction and approximate
  size of each change; the controlled same-process peak above is the primary result.
- Dispose stopped the RAF loop, released model geometries/materials/textures, disposed
  render lists and the renderer, and forced context loss. `js-dispose-complete` took
  24–155 ms in the latest runs. The renderer process returned to its baseline count.

## Startup and spin behavior

- A recent control-created→`mascot.ready` run took 2.94 seconds. Across runs, normal
  samples were about 2.7–4.6 seconds; one `EnsureCoreWebView2Async` outlier took
  12.3 seconds and did not reach ready before the hidden-test timeout.
- Recent phase timings: environment lookup 9 ms, `EnsureCoreWebView2Async` 0.4–1.7 s
  normally, navigation 2.07–2.2 s, module fetch wall time 11–21 ms for five modules,
  renderer creation 17–80 ms, GLB load 16–42 ms, and first frame 45–153 ms after JS
  initialization. The GLB is not the startup bottleneck.
- At the time of C0, `StartSpin` was not wired to WebView readiness and did not wait
  for the overlay. Stage C now wires the Core `NullMascotStage` to the launcher; see
  [docs/MASCOT-C.md](MASCOT-C.md).
- Suggested prewarm policy: do not prewarm at launcher startup. Start preparation on
  the first Surprise Me request, begin the normal spin immediately through
  `NullMascotStage`, and show the mascot only if ready. Keeping the overlay live costs
  about 193 MiB private / 217 MiB working set at peak in the controlled run, with
  about 108 / 101 MiB still present at +10 seconds. Prewarm is not implemented.

## Character, assets, and publish

- At the time of this C0 report, `character.json` recorded `scale=0.48`,
  `yawDegrees=90`, and reference position `x=-0.72, y=0`. It was later tuned to
  `x=-1.0, y=0.52` wheel-radius units for the sit/watch pose; see
  [MASCOT-C.md](MASCOT-C.md) for the current button and wheel layout.
- `assets/web/mascot/lib` contains only the five locally imported modules:
  `three.module.js`, `three.core.js`, `GLTFLoader.js`, `BufferGeometryUtils.js`, and
  `SkeletonUtils.js`. The complete mascot asset folder is 1,646,012 bytes.
- `--no-self-contained` single-file publish produced a 27,850,001-byte executable and
  29,952,667 bytes for the output folder. Self-contained publish produced a
  189,399,334-byte executable; mascot assets remain external in both cases. The
  189 MB size is a self-contained runtime result, not extra files in `lib`. The older
  164 MB artifact was unavailable for a byte-for-byte comparison.

## Gate

At the time of this C0 report, the 250 MiB peak target passed in the controlled run,
memory return at +10 seconds was partial, and physical click/keyboard interaction was
unverified because the app stayed hidden. The subsequent Stage C/D results are in
[docs/MASCOT-C.md](MASCOT-C.md) and [docs/MASCOT-D.md](MASCOT-D.md).
