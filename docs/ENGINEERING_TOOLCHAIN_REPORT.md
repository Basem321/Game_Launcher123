# Engineering Toolchain Report — Radial Launcher

Date: 2026-12-16
Scope: environment and tooling preparation only. No application behavior, production Rust/JS,
API providers, Guard functionality, Tauri CSP/ACL/permissions, or data formats were changed.

Repository: `Basem321/Game_Launcher123` (local clone `C:\Users\basem123\Desktop\RadialLauncher-fixed2`)
Branch at time of setup: `audit/independent-deep-scan`
Working-tree delta from this task: `opencode.json` (new), `deny.toml` (new),
`tests/e2e/` (new), `tests/mock-api/` (new), `.gitignore` (3 ignore lines added).
No production source file was modified.

---

## 1. Detected coding agent and MCP capabilities

| Item | Value |
|---|---|
| Product | OpenCode Desktop (`ai.opencode.desktop`) |
| Version | **2.5.1** (`opencode-cli 2.5.1-x64`, bundled at `%APPDATA%\ai.opencode.desktop\cli\2.5.1-x64\opencode-cli.exe`) |
| Backing service | `http://127.0.0.1:28894` (`opencode service status`) |
| Agent model | DeepSeek V4.1 Flash (provider `opencode`) |
| Official MCP docs | <https://opencode.ai/docs/mcp-servers> (config: <https://opencode.ai/docs/config>) |

Verified capabilities (all confirmed against the official docs above, not assumed):

| Capability | Supported | Evidence |
|---|---|---|
| Local STDIO MCP | Yes | `mcp.servers.<name>.type = "local"` with `command[]`, `cwd`, `environment` |
| Remote HTTP MCP (Streamable HTTP) | Yes | `type = "remote"`, absolute `url` |
| OAuth | Yes (default for remote) | PKCE + CIMD/DCR; `opencode mcp auth` / `/mcps`; credentials stored outside project config |
| Env-var interpolation | Yes | `{env:NAME}` in `environment`/`headers` (shell `$NAME` is *not* expanded) |
| Project-scoped config | Yes | `opencode.json(c)` in the repo root, or `.opencode/opencode.json(c)`; overrides global |
| Tool allow/deny permissions | Yes | `permissions[].action = "<server>_<tool>"` |
| Code Mode grouping | Yes (default) | server tools exposed under `tools.<server>.<tool>` |

Global configuration (`~/.config/opencode/opencode.jsonc`) was **read only** and left untouched
(it contains a single unrelated `shell` setting). All MCP servers were added to the
**project** config.

Not available / not applicable:

- No built-in GitHub integration was present (`opencode mcp list` initially reported
  "No MCP servers configured"; `gh` CLI is not installed), so the optional GitHub MCP is justified.
- OAuth sign-in cannot be completed non-interactively from a shell; it requires `/mcps` in the UI.
- The remote GitHub MCP endpoint has no per-repository scoping control; restriction to
  `Basem321/Game_Launcher123` is procedural (see §2) and must be honoured by the agent/operator.

## 2. MCP servers configured

Project config file: `opencode.json` (repository root, intentionally untracked/never committed
with secrets — it contains no credentials).

```json
{
  "mcp": {
    "servers": {
      "context7":  { "type": "remote", "url": "https://mcp.context7.com/mcp" },
      "github":    { "type": "remote", "url": "https://api.githubcopilot.com/mcp/readonly",
                     "headers": { "X-MCP-Readonly": "true",
                                  "X-MCP-Toolsets": "repos,issues,pull_requests,security_advisories" } },
      "playwright":{ "type": "local",
                     "command": ["npx","-y","@playwright/mcp@0.0.87","--browser","msedge","--isolated","--headless"] }
    }
  }
}
```

| Server | Transport | Status (`opencode mcp list`) | Verification performed |
|---|---|---|---|
| Context7 | Remote Streamable HTTP | **connected** | `resolve-library-id` → `/tauri-apps/tauri`; `query-docs` returned current Tauri v2 WebdriverIO config guidance. (`@wdio/tauri-service` option names were cross-checked against its published npm README via unpkg, not Context7.) |
| Playwright | Local STDIO, pinned `@playwright/mcp@0.0.87` | **connected** | Headless Edge launch, navigation to `https://example.com`, snapshot returned page content, session closed cleanly |
| GitHub | Remote Streamable HTTP, read-only endpoint | **needs authentication** | Config accepted; OAuth not completed (requires interactive `/mcps`). No token/secret was created or stored. |

Playwright safety choices: `--isolated` keeps the browser profile in memory (no personal
profile, cookies, or history are read or persisted); `--headless` avoids focus stealing;
`--browser msedge` uses the already-installed Edge instead of downloading Chromium.

GitHub read-only enforcement is layered: URL path `/mcp/readonly` **and**
`X-MCP-Readonly: true`, with only `repos, issues, pull_requests, security_advisories`
toolsets — no push, merge, branch-deletion, actions, or admin toolsets. Duplicate servers
were not installed; no other GitHub integration existed.

## 3. Configuration locations

| Purpose | Path | State |
|---|---|---|
| Project MCP config | `C:\Users\basem123\Desktop\RadialLauncher-fixed2\opencode.json` | Created by `opencode mcp add` (no secrets) |
| Global OpenCode config | `%USERPROFILE%\.config\opencode\opencode.jsonc` | Read only, unchanged |
| OAuth credentials | Managed by OpenCode outside project config | Context7 token stored by host; GitHub pending |
| WDIO E2E package | `tests\e2e\` (`package.json`, `wdio.conf.js`, `specs/`) | Created |
| Mock media API | `tests\mock-api\mock_media_api.py` | Created |
| cargo-deny policy | `deny.toml` | Created, reviewed |

## 4. Authentication method (no secrets exposed)

| Server | Method | Secret location |
|---|---|---|
| Context7 | OAuth 2.1 (PKCE) via OpenCode's default remote flow | Host-managed credential store; **no API key in repo or config** |
| Playwright | None (local process) | n/a |
| GitHub | OAuth via `/mcps` (pending) — alternatively a securely injected read-only token via `{env:GITHUB_TOKEN}` if OAuth is unavailable | Not yet created; **never** to be written to repository files |

No credential value appears in this report, the repository, logs, or test fixtures.

## 5. Installed tool versions (inspected, not reinstalled)

| Tool | Version | Notes |
|---|---|---|
| Windows | Windows 11 build **26300** | `[Environment]::OSVersion` 10.0.26300 |
| Rust | **1.100.0** (0ef1bc386 2026-11-09) | stable-x86_64-pc-windows-msvc, default |
| Cargo | 1.100.0 | rustup components: cargo, clippy, rust-std, rustc, rustfmt |
| Node.js | **v22.19.0** | Meets the ≥20 requirement; below WDIO 10.2 engine range (see §8) |
| npm | 11.6.1 | |
| Python | **3.13.7** (`py -3.13`) | `py` default is 3.14.0a1 pre-release — pinned tooling to 3.13 |
| Git | 2.50.1.windows.1 | `gh` CLI absent |
| Visual Studio | Community 2022 **17.11.35312.102** | `Microsoft.VisualStudio.Component.VC.Tools.x86.x64` present |
| MSVC toolset | 14.41.34120 | |
| Windows SDK | 10.0.22621 (Windows 11 SDK component) | |
| WebView2 Runtime | **158.0.4370.61** | Machine-wide x64 runtime |
| Microsoft Edge | 159.0.4402.55 | Used by Playwright MCP |
| Semgrep | **1.189.0** | Installed to `%APPDATA%\Python\Python313\Scripts` (not on PATH) |
| cargo-audit | **0.23.0** | `cargo install --locked` |
| cargo-deny | **0.22.3** | `cargo install --locked` |
| cargo-mutants | **27.1.0** | `cargo install --locked` |
| tauri-driver | **2.2.0** | `cargo install --locked` |
| msedgedriver | **158.0.4370.61** | Official Microsoft download, matches WebView2 |
| WebdriverIO | **10.2.0** (`@wdio/cli`, `webdriverio`, local-runner, mocha-framework, spec-reporter) | Pinned |
| @wdio/tauri-service | **1.5.1** | Pinned |
| @playwright/mcp | **0.0.87** | Pinned in MCP command |

Nothing that already worked was reinstalled. No standalone/archived Semgrep MCP package was used.

## 6. Commands actually executed

```powershell
# Host / MCP
opencode-cli.exe --version                 # 2.5.1
opencode-cli.exe mcp list
opencode-cli.exe service status
opencode-cli.exe mcp add context7 --url https://mcp.context7.com/mcp
opencode-cli.exe mcp add github --url https://api.githubcopilot.com/mcp/readonly `
  --header 'X-MCP-Readonly=true' --header 'X-MCP-Toolsets=repos,issues,pull_requests,security_advisories'
opencode-cli.exe mcp add playwright -- npx -y @playwright/mcp@0.0.87 --browser msedge --isolated --headless

# Toolchain verification
rustc --version; cargo --version; rustup show active-toolchain
node --version; npm --version; python --version; py --version; git --version
vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64
vswhere -latest -products * -requires Microsoft.VisualStudio.Component.Windows11SDK.22621

# Static analysis / security
py -3.13 -m pip install --upgrade semgrep
semgrep --version
cargo install --locked cargo-audit
cargo install --locked cargo-deny
cargo install --locked cargo-mutants
cargo install --locked tauri-driver

# Baseline (before any scan)
cargo build --workspace --release
cargo test --workspace --release
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Scans
cargo audit
cargo deny init          # then reviewed/curated deny.toml
cargo deny check
semgrep --config=auto --json --output semgrep.json .
cargo mutants --list --file crates/core/src/guard/policy.rs
cargo mutants --profile release --file crates/core/src/guard/policy.rs --timeout 120

# Native E2E
npm install                       # tests/e2e (pinned versions)
npx wdio --version
npx wdio run wdio.conf.js --spec ./specs/app.spec.js

# Mock API smoke
py -3.13 tests/mock-api/mock_media_api.py --port 8791
curl.exe http://127.0.0.1:8791/health
curl.exe "http://127.0.0.1:8791/resolve?name=mock%3Aok"
curl.exe -o NUL -w "%{http_code}" "http://127.0.0.1:8791/resolve?name=x&scenario=rate_limited"
```

## 7. Successful tests

| Check | Result |
|---|---|
| `cargo build --workspace --release` | 0 errors, 0 new warnings |
| `cargo test --workspace --release` | **398 passed, 0 failed**, 0 ignored (exit 0) |
| `cargo fmt --all -- --check` | clean (exit 0) |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean (exit 0) |
| Semgrep `--config=auto` | 463 rules, 489 files, **1 finding** — triaged false positive, §12 |
| `cargo deny check` (licenses/bans/sources) | pass (0 license rejections after review, 27 duplicate-version warnings, 0 unknown registries/git) |
| `cargo audit` | completed; **3 vulnerabilities + 5 warnings** reported (see §8) — informational, not fixed (out of scope) |
| WebdriverIO E2E vs Release exe | **9 passing, 0 failing** in 11.2 s (1 spec file, 16 s total, exit 0) |
| Mock API smoke | `/health` 200, valid `MediaResult` JSON, 429, 401, PNG fixture 200 |
| Mutation testing (Guard policy) | **20 mutants: 3 caught, 17 missed, 0 unviable/timeout** (6 min). Caught: `PolicyEngine::plan`, `plan_services`, `plan_suspends`. Missed: all `plan_throttles` mutants plus `PolicyError::fmt`, `plan_registry`, and one `==` in `plan_services` — a real coverage gap for the audit phase |

Note: `AGENTS.md` states "267 tests must all pass"; the current workspace suite is **398**
tests and all pass. The number in `AGENTS.md` is stale, not a test failure.

E2E scenarios executed against `target\release\launcher-ui.exe`:

1. Startup renders Wheel View shell (`#wheelSvg`, view buttons, Guard pill)
2. Wheel → Cards → Wheel switching
3. Card search + empty-state/clear-filters path
4. Rapid view switching (5 cycles) — navigation stress
5. Keyboard arrow input without crash
6. Window resize 960×620 → 1280×760 and re-render
7. Settings modal open/close
8. Details controls presence (skips on empty library)
9. Document health + title assertion

Artifacts: `tests\e2e\screenshots\01-startup-wheel.png` … `04-settings.png`,
`tests\e2e\logs\wdio-*.log` (backend/frontend log capture enabled in service options).

## 8. Failed or unavailable tests

| Item | State | Explanation / action |
|---|---|---|
| GitHub MCP | **Awaiting auth** | OAuth must be completed by the operator via `/mcps`; cannot be automated from a shell. No token was created. |
| WDIO first run | **Failed, then fixed** | `tauri-driver` exited: `can not find binary msedgedriver.exe in the PATH`. The service's own auto-download also failed (PowerShell 5.1 TLS error to `msedgedriver.microsoft.com`). Fixed by downloading the official driver **158.0.4370.61** with `curl` into `%USERPROFILE%\.local\bin\msedgedriver` and prepending it to PATH. Second run passed. |
| WDIO engine range | Warning | WDIO 10.2.0 declares Node `>=22.23.4 <23`; host has 22.19.0. Installed and ran successfully, but Node should be upgraded before CI. |
| `cargo audit` | Findings (expected) | 3 vulns in `serde_json 1.0.154` (RUSTSEC-2026-0649, -0650, -0659) + warnings: `chrono` unmaintained (RUSTSEC-2026-0543), yanked `serde/serde_core/serde_derive 1.0.229`, yanked `pin-project-lite 0.2.18`. Deliberately not ignored or patched — remediation belongs to the audit phase. |
| `cargo deny check` | Exit 1 (by design) | Only the advisories check fails, on the same serde_json advisories. `deny.toml` intentionally contains **no** advisory ignores. |
| Full-workspace mutation testing | **Not run (deliberate)** | Requirement: start with selected critical modules; expensive runs are not automatic. Scoped run on `crates/core/src/guard/policy.rs` exercised 20 mutants in ~6 min: 3 caught (`plan`, `plan_services`, `plan_suspends`), **17 missed** (all `plan_throttles` mutants and `PolicyError::fmt`, `plan_registry`). The baseline suite passes tests but leaves throttle-planning logic insufficiently asserted — flagged for the deep scan, not fixed here. `cargo mutants` exits 2 when any mutant survives. Full artifacts in `%TEMP%\radial-toolchain\mutants-policy\mutants.out\`. |
| Real-provider smoke tests | Not run | Require securely supplied credentials; explicitly optional and separate. |
| Destructive Guard/Installer tests | Not run | Require a disposable Windows VM with snapshots (see §9). |
| Data-dependent E2E scenarios (video playback, Fix Match results, collections matrix, audio, restart) | Not automated yet | Need seeded disposable-profile library data and the mock API; listed as prerequisites in §11. |
| `gh` CLI | Absent | Not required; GitHub MCP is the chosen integration. |

## 9. WebdriverIO configuration

File: `tests\e2e\wdio.conf.js` (ESM, test-only package `tests/e2e/package.json`, pinned versions).

```js
services: [['@wdio/tauri-service', {
  driverProvider: 'external',        // official tauri-driver; no embedded test plugin in production
  appBinaryPath: '<repo>\\target\\release\\launcher-ui.exe',
  autoInstallTauriDriver: false,     // pre-installed 2.2.0
  autoDownloadEdgeDriver: true,
  captureBackendLogs: true,
  captureFrontendLogs: true,
  backendLogLevel: 'debug',
  frontendLogLevel: 'debug',
  logDir: 'tests/e2e/logs',
  tauriDriverPort: 4444,
  startTimeout: 90000,
  commandTimeout: 60000,
}]],
capabilities: [{ browserName: 'tauri', 'tauri:options': { application: appBinaryPath } }],
maxInstances: 1,                     // app enforces Local\RadialLauncherUiMutex
framework: 'mocha', reporters: ['spec'],
```

Safety design:

- `APPDATA`/`LOCALAPPDATA` are redirected to `%TEMP%\radial-launcher-e2e-profile` **before** the
  app is spawned; `RADIAL_E2E_PROFILE` and `RADIAL_E2E_BINARY` override; `RADIAL_E2E_ISOLATE=0`
  is only for disposable VMs. Verified: the real `%APPDATA%\RadialLauncher` last-write time
  remained **2026-12-15 20:43** while the isolated profile received `library.json`,
  `settings.json`, `first_seen.json`, `artwork/`, `Logs/`.
- `onPrepare` fails fast if the Release exe is missing or a `launcher-ui.exe` instance is already
  running (single-instance app).
- Failure screenshots are written per failing test (`screenshots/failure-<timestamp>.png`).
- No embedded `tauri-plugin-wdio*`, no test-only capabilities, no CSP/ACL changes.

## 10. Tauri executable used for testing

`C:\Users\basem123\Desktop\RadialLauncher-fixed2\target\release\launcher-ui.exe`
(15,526,400 bytes, built 2026-12-16 09:16 from `cargo build --workspace --release`).

The packaged `RadialLauncher.exe` in the repo root (2026-12-10) was **not** used; testing targets
the current workspace Release build. The session reported `webview2 158.0.4370.61 windows`.

## 11. Remaining prerequisites

1. **GitHub MCP sign-in** — operator runs `/mcps`, selects `github`, completes OAuth; then
   `opencode mcp list` should show `connected`.
2. **Node upgrade (recommended)** — move to Node ≥ 22.23.4 (or 24.x LTS) to satisfy WDIO 10.2
   engine constraints before CI use.
3. **msedgedriver on PATH** — `%USERPROFILE%\.local\bin\msedgedriver` must precede `npx wdio`
   runs, or set `--native-driver`/PATH in the test wrapper. Keep the driver version in step with
   the WebView2 runtime after updates.
4. **Seeded library data** for data-dependent E2E scenarios (video panel, Fix Match, collections,
   audio, restart) — build a disposable-profile fixture set; no real titles/AppIDs in fixtures.
5. **Provider base-URL injection (audit-phase change)** — Steam/IGDB/SteamGridDB/Wikipedia URLs are
   hardcoded `https://`, so only the proxy leg is mockable today; unit-level fakes exist via the
   `HttpTransport` trait (`crates/media/tests/support/mod.rs` `MockTransport`).
6. **Windows VM with snapshots** for destructive/elevated Guard and installer tests; never on the
   primary installation.
7. Optional real-provider smoke tests with credentials supplied via environment/DPAPI, never files.

## 12. Security review of the setup

- **No secrets in the repository.** `opencode.json` holds only URLs and non-secret headers;
  Context7 uses OAuth; GitHub auth is pending. No API keys, tokens, or passwords were written to
  disk in the repo, fixtures, logs, or this report.
- **Project-scoped config only.** Global OpenCode config was read and left untouched; no
  machine-wide changes were made for MCP.
- **Least-privilege GitHub MCP.** Read-only URL + `X-MCP-Readonly: true` + four read toolsets;
  push/merge/branch-delete/admin/actions toolsets are absent. Per-repo restriction is procedural
  (the hosted endpoint cannot scope to a single repository) and must be enforced by the operator.
- **Playwright isolation.** `--isolated` in-memory profile, headless, no personal profile or
  cookies, no filesystem-wide access (`--allow-unrestricted-file-access` not used).
- **No production security changes.** Tauri CSP, ACLs, capabilities, asset-protocol scope, and
  Guard boundaries are unchanged; the E2E harness adds no plugin or permission to production.
- **Runtime isolation.** E2E runs against a disposable `%TEMP%` profile; the operator's real
  library, artwork, settings, and credentials were verified untouched. No game, anti-cheat, or
  unrelated process was launched, killed, suspended, or re-prioritised.
- **Dependency policy is explicit.** `deny.toml` allows only permissive licenses actually present
  in the graph (MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2/3-Clause, ISC, Zlib,
  Unlicense, MPL-2.0, Unicode-3.0, CC0-1.0, CDLA-Permissive-2.0). LGPL/0BSD/MIT-0 branches are
  intentionally not allow-listed; those crates pass via their MIT/Apache branches. Advisory
  ignores are empty so findings stay visible.
- **Semgrep finding triaged.** `hero_adapter.js:94`
  (`insufficient-postmessage-origin-validation`) is a **false positive**: the handler returns
  unless `event.source === heroFrame.contentWindow` and only toggles a CSS class for a boolean
  `fullscreen` message. No app code was changed (out of scope); adding an `origin` check is an
  optional defence-in-depth item for the audit phase.
- **Supply-chain hygiene.** All new tools installed from official sources with `--locked`
  (crates.io) or pinned npm versions; the Edge driver came from `msedgedriver.microsoft.com`.
  The archived `semgrep/mcp` repository and the obsolete `semgrep-mcp` package were not used.
- **No credentials, no commits, no merges.** Nothing was committed or pushed; the branch is
  unchanged apart from the untracked setup files listed at the top.

## Final status table

| Tool | Installed | Verified | Purpose | Limitations |
|---|---|---|---|---|
| OpenCode Desktop 2.5.1 | Pre-existing | Yes (`--version`, `service status`) | Agent host | OAuth requires interactive `/mcps` |
| Context7 MCP | Yes (project config) | Yes (resolved + retrieved Tauri docs) | Library/framework documentation | Docs only; no repo access |
| Playwright MCP 0.0.87 | Yes (project config) | Yes (headless Edge navigation + snapshot) | Browser-mode frontend checks | Not a substitute for Tauri native testing |
| GitHub MCP (read-only) | Configured | **No — awaiting OAuth** | Repository/issue/PR reading | No per-repo scoping; read-only toolsets only |
| Rust 1.100.0 + Cargo | Pre-existing | Yes | Build/test | — |
| Node.js 22.19.0 / npm 11.6.1 | Pre-existing | Yes | E2E tooling | Below WDIO 10.2 engine range |
| Python 3.13.7 | Pre-existing | Yes | Semgrep, mock API | `py` default is 3.14 pre-release |
| Git 2.50.1 | Pre-existing | Yes | VCS | `gh` CLI absent |
| VS 2022 17.11 + MSVC 14.41 | Pre-existing | Yes (vswhere) | Native builds | — |
| Windows SDK 10.0.22621 | Pre-existing | Yes | Native builds | — |
| WebView2 158.0.4370.61 | Pre-existing | Yes (runtime key + E2E session) | App runtime | Must match msedgedriver |
| Semgrep 1.189.0 | Yes | Yes (463 rules, 1 triaged finding) | SAST | Not on PATH; user-site install |
| cargo-audit 0.23.0 | Yes | Yes (3 vulns, 5 warnings reported) | RustSec | Yanked check hit a network timeout |
| cargo-deny 0.22.3 | Yes | Yes (`deny.toml` reviewed) | Licenses/bans/sources/advisories | Advisories fail by design until remediation |
| cargo-mutants 27.1.0 | Yes | Yes (scoped Guard policy run) | Mutation testing | Full-workspace runs intentionally not automated; Guard throttle planning poorly covered (17/20 mutants survived) |
| tauri-driver 2.2.0 | Yes | Yes (E2E session) | Tauri WebDriver bridge | Needs msedgedriver on PATH |
| msedgedriver 158.0.4370.61 | Yes | Yes (E2E session) | WebView2 driver | Must be updated with WebView2 |
| WebdriverIO 10.2.0 | Yes | Yes (9/9 E2E passing) | Native E2E | Single-instance app ⇒ `maxInstances: 1` |
| @wdio/tauri-service 1.5.1 | Yes | Yes | Tauri service (external provider) | Auto Edge-driver download unreliable here |
| Mock media API (stdlib) | Yes | Yes (200/401/429/JSON/PNG smoke) | Offline API failure testing | Proxy leg only; no hardcoded-provider redirection |

Repository is ready for the independent full-codebase deep scan.

## Phase 2 Toolchain and Dependency Addendum (2026-12-16)

This addendum records only changes made during Phase 2; the Phase 1 body above is preserved as written.

- **WebdriverIO Node engine remediation (test-only):** the host Node v22.19.0 / npm 11.6.1 is below the WebdriverIO 10.2.0 `engines` range. A portable **Node v22.24.0 / npm 10.9.9** was installed at `%LOCALAPPDATA%\Programs\node-v22.24.0` and used for `node --test`, `node --check`, and WebdriverIO E2E runs. `tests/e2e/package.json` engines were updated to `>=22.23.4 <23 || >=24.22.1 <25 || >=26.12.1`; `tests/e2e/package-lock.json` is the test-harness lockfile only. No production application or root lockfile changes were made for the test runner, and no production dependency imports the harness.
- **RustSec advisory remediation:** the advisory DB was refreshed (1,651 advisories loaded) and `cargo audit` reported 3 vulnerabilities in `serde_json 1.0.154` (`RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`, `RUSTSEC-2026-0659`) plus yanked `serde` / `serde_core` / `serde_derive 1.0.229` and `pin-project-lite 0.2.18`, and the unmaintained `chrono 0.4.45` warning (`RUSTSEC-2026-0543`). Remediation: `serde_json 1.0.157`, `serde`/`serde_core`/`serde_derive 1.0.230`, `pin-project-lite 0.2.19`, and the direct `chrono` dependency was removed from `crates/launcher-ui/Cargo.toml` in favor of Win32 `GetLocalTime` (`Win32_System_SystemInformation` feature) in `library_history.rs`. Result: `cargo audit` exits 0 with **0 vulnerabilities** and one residual allowed warning (`chrono 0.4.45` unmaintained). `chrono` remains in `Cargo.lock` only as a lockfile entry (optional dependency of `serde_with`/`tauri-utils`); `cargo tree -i chrono --target all -e features` prints nothing, so it is absent from every resolved feature graph. The direct dependency removal does not change the warning because the lock entry itself triggers the audit scanner; it is left visible, not ignored.
- **cargo-deny policy:** `deny.toml` remains with `advisories.ignore = []` (no arbitrary ignores, no downgrades). `cargo deny check` exits 0: `advisories ok, bans ok, licenses ok, sources ok`, with 27 duplicate-version warnings and 0 license/source/bans rejections. The `deny.toml` comment was updated to reflect the Phase 2 remediation and residual `chrono` warning.
- **Mutation testing:** `cargo-mutants 27.1.0` scoped to `crates/core/src/guard/policy.rs` (`--profile release`, timeout 120 s). First run: 3/20 caught, 17 missed. After adding 5 regression tests in `policy_plan_tests.rs` (wired from `policy.rs`, no production policy changes): **20 mutants tested, 20 caught** in 8m (0 missed/unviable/timeout). This supersedes the Phase 1 status table row that reported 17/20 survivors.
- **Semgrep re-run:** Semgrep 1.189.0 (user-site install, `%APPDATA%\Python\Python313\Scripts`, not on PATH) re-run over the tree: 1 result, `crates/launcher-ui/ui/hero_adapter.js:94` (`insufficient-postmessage-origin-validation`), triaged as a false positive because line 98 requires `event.source === frame.contentWindow` and lines 100-101 only toggle a boolean CSS class (`video-fullscreen`). No suppression file or production change was added for this rule.
- **Provider endpoint injection (test-only):** `ProviderEndpoints` in `crates/media/src/sources/endpoints.rs` keeps production default HTTPS URLs unchanged; `ProviderEndpoints::for_mock_base` and `MediaResolver::with_endpoints` are `#[cfg(test)]` only. No environment variable, setting, frontend command, CSP, or ACL exposes endpoint overrides. `tests/mock-api/README.md` was corrected to reflect this.
- **Verification summary (Phase 2 run):** Rust tests 409 passed / 0 failed (up from 398: +5 policy, +1 process-probe Unicode validation, +1 local year-month formatting, +4 provider/API integration tests); JS tests 64 passed / 0 failed (+4 hero-media consumer tests; spin behavior test expanded to 3 tests with fuller assertions); `node --check` 20 non-vendored UI JS files 0 failures; PowerShell AST parse 39 tracked `.ps1` files 0 errors; line-limit check passed (all Rust/non-vendored JS under `crates/` <= 299 lines); `cargo fmt --all -- --check`, clippy `-D warnings`, release build, `cargo audit`, `cargo deny check` all exit 0. Inno Setup `ISCC.exe` was not available, so installer compilation was not executed. Destructive installer/live Guard runs were not executed (no Windows VM).
