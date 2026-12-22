# Radial Launcher Architecture

Rust workspace (the former C#/.NET implementation is preserved only in the
`archive/csharp-final` branch / `csharp-final` tag; all on-disk schemas stayed
compatible — see `docs/DECISIONS.md` and the schema invariants below).

The build is 100% local and $0 cost (`D-LOCAL-ONLY`): no VPS, remote relay
server, kernel/TUN driver, or paid certificate exists. The only hosted
component is the optional free-plan Cloudflare media metadata Worker in
`proxy/` (`D15`, [`docs/PROXY.md`](PROXY.md)), which holds the IGDB and
SteamGridDB keys so the launcher ships none; the app works keyless when it is
off or unreachable.

## 1. Crate layer hierarchy

```mermaid
flowchart TD
    UI[crates/launcher-ui<br/>Tauri 2 + static JS] --> Core[crates/core<br/>models, naming, wheel, guard policy]
    UI --> Discovery[crates/discovery<br/>10 providers + dedup]
    UI --> Media[crates/media<br/>ordered source pipeline]
    UI --> NetPath[crates/network-path<br/>read-only adapter diagnostics]
    UI -->|Named Pipe| Agent[crates/guard-agent<br/>user session]
    Agent -->|Named Pipe| Svc[crates/guard-service<br/>LocalSystem]
    CLI[crates/guard-cli] --> Svc
    Discovery --> Core
    Media --> Core
    IPC[crates/ipc<br/>framed JSON protocol] -.-> Agent
    IPC -.-> Svc
```

### Dependency rules

- **`radial-core`**: pure domain logic and contracts. No Windows API, registry,
  or UI framework dependencies (enforced by its `Cargo.toml`).
- **`radial-discovery`**: read-only game providers (Steam, Epic, GOG, Xbox, EA,
  Ubisoft, Battle.net, Registry, FolderScan, Manual) + source-priority dedup.
  Depends on core; Windows helpers are read-only (registry reads, `IShellLinkW`).
- **`radial-media`**: artwork/metadata resolution. Online media service
  (IGDB via Worker → SteamGridDB via Worker, `online.rs`, `worker_client.rs`,
  `worker_parse*.rs`, `sources/worker*.rs`) → keyless Steam → per-field
  best-image selection (`artwork_select.rs`) → Wikipedia when still no image
  → Local fallback; caches with TTLs, permanent resolved ids
  (`resolved_ids.rs` → `media_ids.json`), failure cache. Blocking `ureq`
  transport (`transport.rs`); no UI types exposed; no provider secret in the
  client (Worker-only).
- **`radial-ipc`**: length-framed JSON over `\\.\pipe\RadialGuard`,
  `RadialGuardAgent`, `RadialGuardEvents` with SDDL DACLs. Clients never pass
  PIDs, paths, or commands to the service.
- **`radial-network-path`**: read-only Windows IP Helper adapter enumeration
  (`GetAdaptersAddresses`) and a pure local spike-warning helper. No adapter,
  route, DNS, or firewall mutation, no probing, no relay/simulation/steering,
  no Guard policy dependency, and no UI types. On non-Windows platforms it
  returns a structured `UnsupportedPlatform` error.
- **`release-sign`**: free local Ed25519 manifest signing/public-key helper
  used optionally by the release workflow.
- **`launcher-ui`**: Tauri 2 shell; static HTML/CSS/JS in `ui/` (no bundler).
  Talks to core/discovery/media/network-path directly and to Guard **only**
  through `guard-agent`. Optional features live in `features.json`
  (`FeaturesConfig`): nine core flags stay locked on; the opt-in flags are
  `images_per_slice`, `themes_json`, `cinematic_mode`,
  `settings_export_import`, and `network_path_engine` (all default off). The
  main Launcher view centers on the wheel/cards, details, Play/Fix Match, and
  one prominent accessible **Lower the Ping!** master switch whose visible
  note states it is a local switch only: no kernel driver, packet interception,
  remote relay, VPS, route change, or traffic simulation, and no base ISP or
  server ping improvement is claimed. Guard controls and read-only Network Path
  diagnostics plus the technical opt-in live in a collapsed-by-default
  **Advanced** dialog (`ui/modules/advanced.js`), so the app stays usable
  without it. The top bar's centered primary navigation has exactly two
  user-facing destinations — **Library** and **Gaming Wrapped** — implemented
  in `ui/modules/primary-navigation.js` with `.primary-nav`/`.primary-nav-link`
  (separate from the Advanced dialog's `.nav-tab` tabs so technical sections
  never share active state). Library returns to the hub via the existing
  `returnToBaseWheel()` history unwind; Gaming Wrapped calls the existing
  `openWrapped()` synthetic-wheel path (`get_play_history` /
  `get_imported_playtime`) with in-flight dedupe and stale-request guards.
  Active state is derived from `state.activeWheel` and resynchronized after
  clicks, `W`, Backspace/Escape, and back/hub navigation; only the synthetic
  `Gaming Wrapped` wheel activates Wrapped, while ordinary collections,
  Random, and Timeline remain Library. The layout is a three-column topbar
  grid that keeps the pill centered on desktop and compacts to icon-only
  controls (labels retained as `aria-label`/`title`) at narrower widths. Both
  ON and OFF go through the transactional `set_lower_ping_enabled` command
  (`lower_ping_commands.rs`), which persists `LowerPingEnabled` in
  `settings.json`, opts into `network_path_engine` on ON (rolling back and
  verifying `LowerPingEnabled` if the second write fails), and persists only
  `LowerPingEnabled=false` on OFF. `launch_helpers.rs` runs a safe post-launch
  helper only after a successful launch: a Guard `GameStarted` notification
  only when legacy `game_guard_enabled` is on; failures are logged and never
  block/fail launch, and no routes/profiles/secrets are touched. The progressive
  **Cinematic Experience** layer (`ui/modules/cinematic-scene.js`,
  `docs/CINEMATIC_EXPERIENCE_DESIGN.md`) reuses `#gameBackdropA`/`#gameBackdropB`,
  existing ambient glows, and live `--accent` tokens for bounded 2.5D parallax
  (`±4 px` backdrop, `±5 px` glows, `±2 px` vignette and 6 fixed motes),
  single-card hover tilt (`±1.5°`, precision pointers only), and brief
  view/Wrapped/selection transitions without touching `#wheelSvg` or
  `#rightCard`; controlled by the separate `CinematicEffects` setting (default
  `true`, distinct from `features.cinematic_mode`), paused when hidden, and
  disabled on `prefers-reduced-motion: reduce` / narrow viewports.
- **`guard-service` / `guard-agent` / `guard-cli`**: service (LocalSystem,
  journaled actuators, ETW demand-gated), per-user-session agent (detector,
  tray, session context), and CLI. See `docs/GUARD_DESIGN.md`.

## 2. End-to-end data pipeline

```
[Installed games on disk/registry]
        ↓
[Discovery: 10 providers] → [core: naming clean/normalize, identity gate]
        ↓
[DetectedGame] → [library.json cache (schema v2) in %APPDATA%\RadialLauncher]
        ↓
[media: MediaResolver pipeline: IGDB/SGDB via Worker → Steam keyless →
 Wikipedia → Local] → [Cache\cache.json, cache_failures.json, overrides.json,
 steam_resolution_cache.json, media_ids.json, install_id.txt]
        ↓
[launcher-ui: wheel render + hero.html via updateHero/stopVideo contract]
        ↓
[optional proxy/ Cloudflare Worker: D1 cache, KV token, SQLite DO gates]
```

## 3. "Where do I add X?" quick reference

| To add... | Put it in... |
|---|---|
| New game launcher / store provider | `crates/discovery/src/providers/` (implement `GameProvider`, register in `default_providers`) |
| New media / metadata source | `crates/media/src/sources/` (wire into the resolver order) |
| New pure domain model or rule | `crates/core/src/` (+ neutral fixture under `tests/fixtures/`) |
| New wheel math | `crates/core/src/wheel.rs` |
| New UI screen / dialog | `crates/launcher-ui/ui/modules/` + a Tauri command in `crates/launcher-ui/src/` |
| New Guard catalog/policy rule | `crates/core/src/guard/` (policy) and service actuators under `crates/guard-service/src/actuators/` |
| New read-only Network Path diagnostic | `crates/network-path/src/adapters/` (no mutation, probing, relay, route, Guard policy, or UI types) |
| New Network Path UI/command | `crates/launcher-ui/ui/modules/network-path-panel.js` + `crates/launcher-ui/src/network_path_commands.rs` (keep `command_manifest.rs`, `capabilities/default.json`, and `ui/hero_adapter.js` in sync) |
| New user setting / feature flag | `LauncherSettings` (settings.json) or `FeaturesConfig` (features.json) in `crates/launcher-ui/src/` |

## 4. Invariant contracts

1. **User data compatibility**: file names and schemas in
   `%APPDATA%\RadialLauncher\` (`library.json` v2, `settings.json`,
   `overrides.json`, `cache_failures.json`, `Cache\cache.json`,
   `steam_resolution_cache.json`, `pins.json`, `hidden.json`,
   `launch_history.json`, `accent_cache.json`, `features.json`,
   `media_ids.json`, `install_id.txt`) and
   `Documents\Game Groups\_playtime.json` / `_launches.json` never change
   shape; new settings go in new files. `settings.json` adds `LowerPingEnabled`
   (bool, default false; missing/legacy files load false), `OnlineMediaEnabled`
   (bool, default true) and optional `MediaProxyUrl` (public Worker URL)
   while preserving unknown keys and `GameGuardEnabled`; IPC/UI expose
   `lowerPingEnabled` / `onlineMediaEnabled` in camelCase. Removed keys from
   earlier versions (`lower_ping_remote`, `lower_ping_steering`, legacy
   media-proxy fields, etc.) are ignored on load and preserved untouched on
   field-scoped writes. Legacy `keys.json`/DPAPI credential fields stay
   readable only for the hidden developer own-key path
   (`RADIAL_MEDIA_DEV_OWN_KEYS=1`), never written by the UI. Legacy
   `network_path*.json` files are presence-checked only and never parsed,
   written, or deleted.
2. **Hero message contract**: `window.updateHero(...)`, `window.stopVideo()`,
   and `{type:"fullscreen", value:bool}` messages between shell and hero
   frame stay identical.
3. **No heavy frameworks**: no DI containers; `guard-service` uses no async
   runtime; UI is framework-free static JS.
4. **Secret privacy**: provider keys live only as Worker secrets
   (`wrangler secret put`), never in the client binary, UI, logs, or commits.
   `crates/media/src/Secrets.rs` stays untracked and empty; the legacy
   direct-key path is developer-only behind `RADIAL_MEDIA_DEV_OWN_KEYS=1`.
   `RADIAL_DISTRIBUTION=1` builds run `tools/check-distribution-secrets.ps1`
   and `tools/check-committed-secrets.mjs` (`docs/SECRETS.md`,
   `docs/PROXY.md`).
5. **Guard safety**: deny list always wins; `journal.json` fsynced before any
   OS mutation; rollback LIFO; the game/anti-cheat process is never opened,
   suspended, throttled, or killed.
6. **Local-only safety**: user-mode only — no kernel or TUN/TAP driver,
   WinDivert, Npcap, WFP callouts, DLL injection, API hooking, game-memory access,
   game-process handles, default-route/DNS/firewall/adapter changes, VPS/remote
   relay, hosted traffic proxy, or traffic simulation. The optional
   free-plan media metadata Worker (`proxy/`) is not a traffic proxy: it only
   answers metadata/art requests and never carries game traffic. Network Path commands are
   read-only diagnostics (adapters, warnings, `probeStatus: not_run`). Game
   launch records and Guard policy are never modified. Post-launch auto-run
   only sends `GameStarted` when `game_guard_enabled` is on. The Lower the
   Ping! transaction is cross-store (`settings.json` + `features.json`), so it
   uses explicit best-effort compensation, not a single atomic transaction:
   load authoritative state, write only `LowerPingEnabled` (field-scoped
   read-modify-write under `json_store::update_json_object`), verify, write
   only `network_path_engine`, verify, and on second-write failure rewrite and
   verify only the previous `LowerPingEnabled` value, distinguishing original
   and rollback failures; an ambiguous first-write failure re-reads and
   restores only that field when it changed. Every cooperating process that
   reads or writes `settings.json`/`features.json`
   (`get/set_launcher_settings`, `get/set_features`, `set_lower_ping_enabled`,
   `lower_ping_set_game_consent`, and `media_resolve::set_media_credentials_sync`)
   holds `settings_tx::lock_settings_transaction()` across its whole
   operation: a Windows named mutex `Local\RadialLauncher.SettingsTx.<sha256(
   canonical lowercased data dir)>` (`CreateMutexW` + bounded
   `WaitForSingleObject` 10 s; `WAIT_ABANDONED` accepted; RAII
   `ReleaseMutex`/`CloseHandle`; released by the OS on process death, so no
   stale lock file), then the in-process `SETTINGS_TRANSACTION_LOCK` mutex.
   Equivalent path forms share one mutex; independent data directories are
   isolated. Lock order is cross-process named mutex → in-process transaction
   mutex → artwork configuration lock (credentials only) → `json_store`
   per-path mutex → `{path}.lock` sidecar and is never reversed or held across
   adapter/network/audio/UI work. Writes are field-scoped (`settings_fields.rs`),
   so unrelated fields, unknown keys, and concurrent unrelated updates from
   separate processes are preserved; the UI passes `changed: [fields]` and
   merges only returned fields. A crash between the two files leaves a
   detectable degraded state (ON is shown only when both flags are on) that
   toggling Off then On recovers; a later ON also completes both fields under
   the lock. Non-cooperating external editors do not take the named mutex (each
   per-file read-modify-write still holds the `json_store` sidecar lock).
   Genuine separate-OS-process tests run the production lock and persistence
   in spawned child processes (see `docs/LOWER_PING_DESIGN.md`). The UI
   single-instance mutex (`Local\RadialLauncherUiMutex`, gated by
   `tray_single_instance` and skipped by early CLI flags/helpers) is not relied
   on for transaction safety. The UI re-reads authoritative state after any
   failure and shows degraded/inconsistent state rather than claiming ON.

## 5. Installer

One elevated `Setup.exe` (Inno Setup, `installer/RadialSetup.iss`) installs
`launcher-ui.exe`, `guard-service.exe`, `guard-cli.exe`, and `guard-agent.exe`
into `%ProgramFiles%\RadialGuard`, then runs the bundled
`RadialGuard.Install.ps1` for ACLs, `%ProgramData%` config, service
registration (LocalSystem, delayed-auto, failure restarts), per-user Run key,
and Explorer "Open Radial Menu" keys. The wizard's Select Additional Tasks
page offers **Create a desktop shortcut** (checked by default; `checkedonce`
keeps upgrades faithful to the user's choice) that places `Radial Launcher.lnk`
for `{app}\launcher-ui.exe` on the all-users desktop (`{autodesktop}`), which
Inno removes on uninstall. Optional `-HardenService` applies
`sc sidtype`/`sc privs` hardening and is rolled back by the uninstaller.
Uninstall runs `RadialGuard.Uninstall.ps1` first and refuses to continue while
a rollback journal remains. Build with `build.ps1` (stages `dist\stage\`,
compiles `dist\Setup.exe` when Inno Setup 6 is present, runs the
distribution-secrets check when `RADIAL_DISTRIBUTION=1`). Releases are free
local builds with `SHA256SUMS.txt`; there is no paid code-signing certificate
and no DLL or helper binary is downloaded or staged. Auto-update is built but
conservative: `auto_update.json` defaults `auto_update_check` to false,
manifests are Ed25519-verified against `assets/data/update_pubkey.txt`
(placeholder `REPLACE_ME` refuses to run), optional signing uses the free local
`crates/release-sign` tool, and nothing downloads or executes without explicit
confirmation (`docs/AUTO_UPDATE_DESIGN.md`).
