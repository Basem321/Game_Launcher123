# Radial Launcher Architecture

Rust workspace (the former C#/.NET implementation is preserved only in the
`archive/csharp-final` branch / `csharp-final` tag; all on-disk schemas stayed
compatible — see `docs/DECISIONS.md` and the schema invariants below).

## 1. Crate layer hierarchy

```mermaid
flowchart TD
    UI[crates/launcher-ui<br/>Tauri 2 + static JS] --> Core[crates/core<br/>models, naming, wheel, guard policy]
    UI --> Discovery[crates/discovery<br/>10 providers + dedup]
    UI --> Media[crates/media<br/>ordered source pipeline]
    UI --> NetPath[crates/network-path<br/>user-mode relay, tunnel, route owner]
    UI -->|Named Pipe| Agent[crates/guard-agent<br/>user session]
    UI -->|elevated pipe| Helper[crates/steering<br/>lower-ping-helper]
    Agent -->|Named Pipe| Svc[crates/guard-service<br/>LocalSystem]
    CLI[crates/guard-cli] --> Svc
    Discovery --> Core
    Media --> Core
    IPC[crates/ipc<br/>framed JSON protocol] -.-> Agent
    IPC -.-> Svc
    Relay[crates/relay<br/>radial-relay server] -.-> NetPath
```

### Dependency rules

- **`radial-core`**: pure domain logic and contracts. No Windows API, registry,
  or UI framework dependencies (enforced by its `Cargo.toml`).
- **`radial-discovery`**: read-only game providers (Steam, Epic, GOG, Xbox, EA,
  Ubisoft, Battle.net, Registry, FolderScan, Manual) + source-priority dedup.
  Depends on core; Windows helpers are read-only (registry reads, `IShellLinkW`).
- **`radial-media`**: artwork/metadata resolution (Steam → Media Proxy → IGDB →
  SteamGridDB → Wikipedia → Local fallback), caches with TTLs, failure cache.
  Blocking `ureq` transport; no UI types exposed.
- **`radial-ipc`**: length-framed JSON over `\\.\pipe\RadialGuard`,
  `RadialGuardAgent`, `RadialGuardEvents` with SDDL DACLs. Clients never pass
  PIDs, paths, or commands to the service.
- **`radial-network-path`**: independent user-mode Network Path engine
  (loopback-only direct relay/SOCKS5 client, `RNP1` v1 AEAD protocol, bounded
  multipath/simulation, read-only IP Helper adapter/route discovery, and
  separately confirmed/journaled `/32`/`/128` host-route ownership). No Guard
  policy dependency, no UI types, no capture driver/injection/hooking. See
  `docs/LOWER_PING_DESIGN.md`.
- **`radial-relay`**: standalone authenticated relay server (the only crate
  that uses tokio): X25519 handshake, HKDF-SHA256 session keys, client
  allowlist, destination policy, rate/session limits, and the
  `keygen`/`add-client`/`link`/`check`/`serve` CLI. No live relay URL or key
  ships in the repository.
- **`radial-steering`** (bin `lower-ping-helper`): Wintun-based IPv4 UDP
  steering helper, opt-in behind `lower_ping_steering`; IPv4/UDP parser,
  stateful NAT, per-destination relay transport, fail-open engine,
  Authenticode-checked `wintun.dll` loading, SDDL named pipe
  `\\.\pipe\RadialLowerPingHelper`, and journaled `/32` routes.
- **`release-sign`**: Ed25519 manifest signing/public-key helper used by the
  release workflow.
- **`launcher-ui`**: Tauri 2 shell; static HTML/CSS/JS in `ui/` (no bundler).
  Talks to core/discovery/media/network-path directly and to Guard **only**
  through `guard-agent`. Optional features live in `features.json`
  (`FeaturesConfig`): nine core flags stay locked on; the opt-in flags are
  `images_per_slice`, `themes_json`, `cinematic_mode`,
  `settings_export_import`, `network_path_engine`, `lower_ping_remote`, and
  `lower_ping_steering` (all default off). The main
  Launcher view centers on the wheel/cards, details, Play/Fix Match, and one
  prominent accessible **Lower the Ping!** master switch whose visible note
  states it is experimental, runs in a separate elevated helper for IPv4 UDP
  only when explicitly opted in, fails open, and does not guarantee lower ping.
  Guard
  and Network Path panels plus technical opt-ins live in a collapsed-by-default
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
  controls (labels retained as `aria-label`/`title`) at narrower widths. Both ON and OFF go through the transactional
  `set_lower_ping_enabled` command (`lower_ping_commands.rs`), which persists
  `LowerPingEnabled` in `settings.json`, opts into `network_path_engine` on ON
  (rolling back and verifying `LowerPingEnabled` if the second write fails),
  and stops the loopback simulator ungated on OFF. `launch_helpers.rs` runs
  independent safe post-launch helpers only after a successful launch: a Guard
  `GameStarted` notification only when legacy `game_guard_enabled` is on, and
  —independently—when `lower_ping_enabled` and `network_path_engine` are on, a
  deterministic loopback reference simulation (seed 1, `SingleBest`) on a
  detached thread; neither helper's failure prevents the other, failures are
  logged and never block/fail launch, and no routes/profiles/secrets are
  touched.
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
[media: MediaResolver pipeline] → [Cache\cache.json, cache_failures.json,
                                    overrides.json, steam_resolution_cache.json]
        ↓
[launcher-ui: wheel render + hero.html via updateHero/stopVideo contract]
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
| New Network Path protocol/relay/route rule | `crates/network-path/src/` (no Guard policy or UI types; route mutations stay journal-first and host-route-only) |
| New Network Path UI/command | `crates/launcher-ui/ui/modules/network-path-panel.js` + `crates/launcher-ui/src/network_path_*.rs` (keep `command_manifest.rs`, `capabilities/default.json`, and `ui/hero_adapter.js` in sync) |
| New user setting / feature flag | `LauncherSettings` (settings.json) or `FeaturesConfig` (features.json) in `crates/launcher-ui/src/` |

## 4. Invariant contracts

1. **User data compatibility**: file names and schemas in
   `%APPDATA%\RadialLauncher\` (`library.json` v2, `settings.json`,
   `overrides.json`, `cache_failures.json`, `Cache\cache.json`,
   `steam_resolution_cache.json`, `pins.json`, `hidden.json`,
   `launch_history.json`, `accent_cache.json`, `features.json`) and
   `Documents\Game Groups\_playtime.json` / `_launches.json` never change
   shape; new settings go in new files. Network Path adds separate
   `network_path.json` (schema v1), `network_path_secrets.json` (DPAPI), and
   `network_path_routes.json` (fsynced route journal) without altering older
   files. `settings.json` adds `LowerPingEnabled` (bool, default false;
   missing/legacy files load false) while preserving unknown keys and
   `GameGuardEnabled`; IPC/UI expose `lowerPingEnabled` in camelCase. Secrets
   in `settings.json` stay DPAPI-wrapped (`dpapi:v1:` prefix, bare base64 still
   readable).
2. **Hero message contract**: `window.updateHero(...)`, `window.stopVideo()`,
   and `{type:"fullscreen", value:bool}` messages between shell and hero
   frame stay identical.
3. **No heavy frameworks**: no DI containers; `guard-service` uses no async
   runtime; UI is framework-free static JS.
4. **Secret privacy**: keys only in gitignored `crates/media/src/Secrets.rs`,
   env vars, or DPAPI settings — never logged or committed. Network Path
   secrets live only in `network_path_secrets.json` as `dpapi:v1:` values
   (see `docs/SECRETS.md`).
5. **Guard safety**: deny list always wins; `journal.json` fsynced before any
   OS mutation; rollback LIFO; the game/anti-cheat process is never opened,
   suspended, throttled, or killed.
6. **Network Path safety**: user-mode only — no kernel driver, WinDivert, WFP
   callouts, DLL injection, game-memory access, or game-process handles. The
   optional Wintun steering helper runs in a separate elevated process behind
   `lower_ping_steering` and fails open. Relay binds only loopback locally;
   remote peers require `lower_ping_remote`, an imported `radial-relay://` link,
   and explicit fingerprint confirmation. Route mutation is limited
   to exact-match owned `/32`/`/128` host routes, requires an unexpired preview
   token plus elevation, journals with `fsync` before creation, and restore
   deletes only journaled `RadialLauncher.NetworkPath` rows. Game launch
   records and Guard policy are never modified. Post-launch auto-run only
   sends `GameStarted` when `game_guard_enabled` is on and, independently,
   starts the loopback-only deterministic simulation when `lower_ping_enabled`
   and `network_path_engine` are on; it never mutates routes/profiles/secrets/
   adapters or system networking, and has no game-exit hook. The Lower the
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
   and `media_resolve::set_media_credentials_sync`) holds
   `settings_tx::lock_settings_transaction()` across its whole operation: a
   Windows named mutex `Local\RadialLauncher.SettingsTx.<sha256(canonical
   lowercased data dir)>` (`CreateMutexW` + bounded `WaitForSingleObject` 10 s;
   `WAIT_ABANDONED` accepted; RAII `ReleaseMutex`/`CloseHandle`; released by
   the OS on process death, so no stale lock file), then the in-process
   `SETTINGS_TRANSACTION_LOCK` mutex. Equivalent path forms share one mutex;
   independent data directories are isolated. Lock order is cross-process
   named mutex → in-process transaction mutex → artwork configuration lock
   (credentials only) → `json_store` per-path mutex → `{path}.lock` sidecar
   and is never reversed or held across route/simulator/network/audio/UI work.
   Writes are field-scoped (`settings_fields.rs`), so unrelated fields,
   unknown keys, and concurrent unrelated updates from separate processes are
   preserved; the UI passes `changed: [fields]` and merges only returned
   fields. A crash between the two files leaves a detectable degraded state
   (ON is shown only when both flags are on) that toggling Off then On
   recovers; a later ON also completes both fields under the lock.
   Non-cooperating external editors do not take the named mutex (each
   per-file read-modify-write still holds the `json_store` sidecar lock).
   Genuine separate-OS-process tests run the production lock and persistence
   in spawned child processes (see `docs/LOWER_PING_DESIGN.md`). The UI
   single-instance mutex (`Local\RadialLauncherUiMutex`,
   gated by `tray_single_instance` and skipped by early CLI flags/helpers) is
   not relied on for transaction safety. The UI re-reads authoritative state
   after any failure and shows degraded/inconsistent state rather than
   claiming ON.

## 5. Installer

One elevated `Setup.exe` (Inno Setup, `installer/RadialSetup.iss`) installs
`launcher-ui.exe`, `guard-service.exe`, `guard-cli.exe`, and `guard-agent.exe`
into `%ProgramFiles%\RadialGuard`, stages `lower-ping-helper.exe` and the
signed `wintun.dll` next to the launcher when present,
then runs the bundled `RadialGuard.Install.ps1` for ACLs, `%ProgramData%`
config, service registration (LocalSystem, delayed-auto, failure restarts),
per-user Run key, and Explorer "Open Radial Menu" keys. Optional
`-HardenService` applies `sc sidtype`/`sc privs` hardening and is rolled back by
the uninstaller. Uninstall runs
`RadialGuard.Uninstall.ps1` first and refuses to continue while a rollback
journal remains. Build with `build.ps1` (stages `dist\stage\`, compiles
`dist\Setup.exe` when Inno Setup 6 is present, runs the distribution-secrets
check when `RADIAL_DISTRIBUTION=1`). Code signing runs in the release workflow
when the owner supplies a certificate. Auto-update is built but conservative:
`auto_update.json` defaults `auto_update_check` to false, manifests are
Ed25519-verified against `assets/data/update_pubkey.txt` (placeholder
`REPLACE_ME` refuses to run), and nothing downloads or executes without
explicit confirmation (`docs/AUTO_UPDATE_DESIGN.md`).
