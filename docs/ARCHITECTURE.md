# Radial Launcher Architecture

Rust workspace (the former C#/.NET implementation is preserved only in the
`archive/csharp-final` branch / `csharp-final` tag; all on-disk schemas stayed
compatible — see `docs/PARITY_REPORT.md`).

## 1. Crate layer hierarchy

```mermaid
flowchart TD
    UI[crates/launcher-ui<br/>Tauri 2 + static JS] --> Core[crates/core<br/>models, naming, wheel, guard policy]
    UI --> Discovery[crates/discovery<br/>10 providers + dedup]
    UI --> Media[crates/media<br/>ordered source pipeline]
    UI --> NetPath[crates/network-path<br/>user-mode relay, tunnel, route owner]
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
  `docs/NETWORK_PATH_ENGINE_DESIGN.md`.
- **`launcher-ui`**: Tauri 2 shell; static HTML/CSS/JS in `ui/` (no bundler).
  Talks to core/discovery/media/network-path directly and to Guard **only**
  through `guard-agent`. Optional features live in `features.json`
  (`FeaturesConfig`): nine core flags stay locked on; the five opt-in flags are
  `images_per_slice`, `themes_json`, `cinematic_mode`,
  `settings_export_import`, and `network_path_engine` (default off). The
  top-level tabs are **Launcher**, **Guard**, and **Network** (the latter
  dedicated to explicit user-mode Network Path controls).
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
   files. Secrets in `settings.json` stay DPAPI-wrapped (`dpapi:v1:` prefix,
   bare base64 still readable).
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
6. **Network Path safety**: user-mode only (no WinDivert/Wintun/TAP/Npcap/WFP/
   drivers/injection/hooking); relay binds only loopback; custom remote peer
   activation is rejected with `RemoteModeDisabled`; route mutation is limited
   to exact-match owned `/32`/`/128` host routes, requires an unexpired preview
   token plus elevation, journals with `fsync` before creation, and restore
   deletes only journaled `RadialLauncher.NetworkPath` rows. Game launch
   records and Guard policy are never modified.

## 5. Installer

One elevated `Setup.exe` (Inno Setup, `installer/RadialSetup.iss`) installs
`launcher-ui.exe`, `guard-service.exe`, `guard-cli.exe`, and `guard-agent.exe`
into `%ProgramFiles%\RadialGuard`,
then runs the bundled `RadialGuard.Install.ps1` for ACLs, `%ProgramData%`
config, service registration (LocalSystem, delayed-auto, failure restarts),
per-user Run key, and Explorer "Open Radial Menu" keys. Uninstall runs
`RadialGuard.Uninstall.ps1` first and refuses to continue while a rollback
journal remains. Build with `build.ps1` (stages `dist\stage\`, compiles
`dist\Setup.exe` when Inno Setup 6 is present). No signing, no auto-update.
