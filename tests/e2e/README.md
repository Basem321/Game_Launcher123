# Radial Launcher — Tauri E2E (WebdriverIO, test-only)

Native end-to-end harness driving the **actual Release executable**
(`target\release\launcher-ui.exe`) through WebdriverIO +
`@wdio/tauri-service` using the official **external** `tauri-driver`
provider. This package is test-only: it is not imported by the app, adds
no embedded test plugin and no test-only capabilities to production
builds, and does not change production Tauri permissions/CSP.

## Prerequisites

- Rust stable + `cargo build --workspace --release` (produces the exe above)
- `cargo install --locked tauri-driver` (external provider binary)
- Node.js matching WebdriverIO 10.2 engines (`>=22.23.4 <23 || >=24.22.1 <25 || >=26.12.1`; Phase 2 verified with portable Node v22.24.0 / npm 10.9.9)
- Edge + WebView2 Runtime (the service auto-manages MSEdgeDriver)
- The production launcher must be **closed** (single-instance mutex)

```powershell
cargo build --workspace --release
cargo install --locked tauri-driver
cd tests\e2e
npm install
npm run test:e2e
```

> Node note: WebdriverIO 10.2.0 declares `engines: node >=22.23.4 <23 || >=24.22.1 <25 || >=26.12.1`.
> The host's original Node v22.19.0 was below that range; E2E runs use a portable
> Node v22.24.0 (`%LOCALAPPDATA%\Programs\node-v22.24.0\node.exe`). This affects only the
> test harness, not the production app.

## Profile isolation (safety)

`wdio.conf.js` redirects `APPDATA`/`LOCALAPPDATA` to a disposable profile
(default `%TEMP%\radial-launcher-e2e-profile`, override with
`RADIAL_E2E_PROFILE`) **before** the app is spawned, so tests never touch
the real `%APPDATA%\RadialLauncher` library/settings/credentials.
`RADIAL_E2E_BINARY` overrides the executable path. Set
`RADIAL_E2E_ISOLATE=0` only inside a disposable VM.

Optional test-host environment overrides (leave unset for normal runs):

- `EDGEDRIVER_VERSION=<x.y.z.w>` — bypasses registry probing when `reg query`
  is blocked on the automation host; the service downloads and prepends the
  matching msedgedriver for that exact version.
- `RADIAL_E2E_WEBVIEW_ARGS="--no-sandbox"` — forwards extra WebView2 browser
  arguments through `tauri:options.webviewOptions.additionalBrowserArguments`
  when the automation host's own job/sandbox blocks the nested WebView2
  renderer sandbox (renderer never starts, WebView2 target URL stays empty).

Outputs (git-ignored): `screenshots/` (per-step + failure captures),
`logs/` (service log dir; backend/frontend log capture is enabled in the
service options and surfaces in WDIO reports).

## Config keys

`driverProvider: 'external'`, `appBinaryPath` → `target\release\launcher-ui.exe`,
`captureBackendLogs/captureFrontendLogs: true` (debug level),
`autoDownloadEdgeDriver: true`, `maxInstances: 1` (single-instance app).

## Scenario coverage

`specs/app.spec.js` (9 tests, unchanged from baseline) covers: startup render,
Wheel↔Cards switching, card search + empty state, rapid navigation stress,
keyboard input tolerance, window resize, Settings open/close, conditional
details controls, document-health assertion, screenshots + log capture.

`specs/expanded.spec.js` (7 tests, Phase 2) runs against a seeded disposable
profile, a deterministic startup wheel (`RADIAL_LAUNCHER_STARTUP_TARGET`) and
the local mock media API (`tests/mock-api/mock_media_api.py`):
pinned-order + Cards filter restore (IND-01), synthetic Timeline/Random/Wrapped
wheels, spin pointer suppression (IND-02), real keyboard selection and blocked
context shortcuts during a delayed spin backend response (IND-07), deterministic
Surprise Me landings across all three pages with keyboard/details/page-boundary
synchronization, rapid switching + Fix Match + hero video fallback (IND-06 video
URL safety), and audio mute/persistence/lifecycle error handling. Surprise Me
randomness is pinned at the test boundary (`Math.random` restored after each
click) so no production randomization changes; the tests reset to page 1 before
keyboard normalization so earlier random landings cannot leak into later tests.
No real game is launched.

`npm run test:e2e` runs `test:e2e:smoke` then `test:e2e:expanded` as separate
WebdriverIO invocations because each session seeds/resets the isolated profile
in `beforeSession`. Running both spec files in one session is rejected by the
config guard.
