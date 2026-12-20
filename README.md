# Radial Launcher

A high-performance, emote-wheel-style game and app launcher for Windows (Rust / Tauri 2). Open the launcher and a sleek radial wheel appears: your active library stays in the center, and every discovered game is a slice around it. Point at a slice to preview trailers, synopsis, and cinematic wallpapers, click to launch, or roll the dice.

![platform](https://img.shields.io/badge/platform-Windows%2010%2F11-lightgrey)
![Rust](https://img.shields.io/badge/Rust-Tauri%202-orange)
![architecture](https://img.shields.io/badge/architecture-x64-blue)
![license](https://img.shields.io/badge/license-MIT-green)

```
              ╭───────────╮
              │  center   │      group name / active game in the middle
        ╭─────┼───────────┼─────╮
        │ DS1 │   Dark    │ DS2 │   each game is an animated slice
        ╰─────┼───────────┼─────╯
              │  Souls    │
              ╰───────────╯
```

---

## What's New & Core Features

### 🔍 Automated Multi-Source Game Discovery Engine
Radial Launcher automatically discovers games installed across your entire PC with **zero hardcoded paths or game titles**:
- **Steam**: Reads `libraryfolders.vdf` across all drives, parses `appmanifest_*.acf` files, validates `StateFlags` (fully installed bit 4), and filters out redistributables and tools.
- **Epic Games Store**: Parses `.item` manifests in `EpicGamesLauncher\Data\Manifests`.
- **GOG Galaxy**: Reads registry installation databases (`gog.com://` protocol launch).
- **Xbox App / Microsoft Store**: Scans `XboxGames` on all drives and detects UWP gaming packages.
- **EA Desktop / Origin**: Detects installed games from EA Desktop manifests and registry keys.
- **Ubisoft Connect**: Detects games via `SOFTWARE\Ubisoft\Launcher\Installs` (`uplay://` launch).
- **Battle.net**: Detects Blizzard game installations across fixed drives.
- **Windows Registry**: Safely scans `HKLM` and `HKCU` uninstall keys for registered PC games.
- **Dynamic Folder & Cracked Game Scanner (`FolderScanProvider`)**:
  - Dynamically discovers game containers (`Desktop\games`, `C:\Games`, `D:\Games`, `E:\SteamLibrary`, etc.).
  - Recursively finds nested game executables (e.g. `ELDEN RING\Game\eldenring.exe`, `Bloodborne\bbport-windows\Bloodborne.exe`, `Dark Souls 2`, etc.).
  - Intelligently filters out installers, crash handlers, redistributables, tools, and dev environments.
  - Parses desktop `.lnk` shortcuts and `.url` Steam internet shortcuts.
- **Manual Custom Games**: Add personal or custom titles to `%APPDATA%\RadialLauncher\games.json`.
- **Cached Library**: Discovery results persist in `library.json` (schema v2); a fresh scan runs on start and on demand (↻ rescan button).

### 🧠 Smart SteamIdResolver & NameCleaner
- **Spacewar (AppID 480) blocking**: Never mistakes Steam-emulated or cracked games for Spacewar — and any library entry named "Spacewar" or claiming AppID 480 is removed entirely.
- **Emulator Config Parser**: Inspects local game directories for `steam_appid.txt`, `steam_emu.ini`, `ColdClientLoader.ini`, `cream_api.ini`, and `configs.app.ini`.
- **Externalized Name Cleaning (`assets/data/name_filters.json`)**: Cleans release group tags (CODEX, FitGirl, EMPRESS, SKIDROW, etc.), version numbers, and junk keywords.
- **Levenshtein Fuzzy Matching**: Queries Steam Store search with normalized similarity scoring (≥ 0.80 confidence threshold).
- **Right-Click "Fix Steam Match"**: Live search Steam inside a dedicated dialog to manually re-link any game, saved permanently to `%APPDATA%\RadialLauncher\overrides.json`.

### 🌐 Dynamic Multi-Source Game Media
- Resolution chain with first-complete-wins semantics: **Steam → Media Proxy → IGDB → SteamGridDB → Wikipedia → Local fallback**; later sources only fill missing pieces.
- **Game identity gate**: Steam and IGDB are the two authorities that decide whether an installed title is a game. When both definitively answer "unknown" (no manual override, not a manual entry, no network error), the title is marked "not a game" for 30 days and removed from the library on the next scan. Any network error, rate limit, or key problem keeps the game — never delete on doubt.
- Builds up to five generic title candidates from separators and configurable search-noise words in `assets/data/name_filters.json`.
- Checks Steam results against app type and title similarity before accepting them; reduced title candidates require a stricter match.
- **Spacewar (AppID 480) is rejected at every resolution path** — a trusted AppID from emulator files must never be 480.
- Fetches IGDB artworks + multiple YouTube trailers, SteamGridDB heroes/logos/grids, and Wikipedia fallback artwork when upstream sources come up short.
- **Optional media proxy**: point **Settings → Media Proxy URL** at a deployed `proxy/worker.js` (Cloudflare Worker) to keep API keys server-side; see `docs/PROXY.md`.
- Configure providers through **Settings → Media Providers** (with a one-click **Test keys** button) or `%APPDATA%\RadialLauncher\keys.json`; saved settings encrypt provider secrets with Windows DPAPI.
- **Failure cache + rate-limit protection**: per `(game, source)` failures are remembered — not-found 7 days, network/429 24 hours (`cache_failures.json`) — so offline or rate-limited providers stop hammering the APIs.
- **Rescan Media** context-menu action re-runs the chain for one game (bypasses caches), and **Fix Match** now searches Steam, IGDB, and SteamGridDB in three tabs; overrides in `overrides.json` always win.
- Per-game media diagnostics are written to `%APPDATA%\RadialLauncher\logs\media_lookup.log`.

### 🃏 Cards View (Wheel / Cards Library Modes)
- The left library area switches between the classic **Wheel View** and a **Cards View** grid (up to three portrait cards per row, independently scrollable); the right-side details/video panel, selection, and trusted launch flow are identical in both modes. The last-used mode persists in `settings.json` (`DisplayMode`).
- Cards support real search (title/aliases/source/genre), sorting (Recently/Most/Least Played, Name, First Seen — when Radial Launcher first recorded the game; the library has no historical install date), last-played time filters (Today = local calendar day; 7/30 days = rolling windows), the collection selector (All Games, Pinned, Recently Played, sources, genres), and pin/unpin via the existing context menu.
- Portrait artwork resolves resolver media first (manual Fix Match overrides win), then verified Steam library capsules/header (keyless CDN, AppID-gated) or SteamGridDB grids (API v2, optional DPAPI/env credentials only), cached under `%APPDATA%\RadialLauncher\artwork\` with a 24h negative cache; failures fall back to the exe icon and a deterministic per-game placeholder — never wrong or blank art. **No API keys are required for anything**: see `docs/ZERO_API_KEY_EXPERIENCE.md`.
- The main Launcher view keeps the wheel/cards, details, Play/Fix Match, and one prominent accessible **Lower the Ping!** switch. Guard and Network Path panels plus technical opt-ins live in a collapsed-by-default **Advanced** dialog opened from the top bar, so the app stays usable without it. See `docs/LIBRARY_CARDS_REPORT.md` and `docs/NETWORK_PATH_ENGINE_DESIGN.md`.

### 🧭 Primary Navigation (Library / Gaming Wrapped)
- The top bar has a centered two-destination pill using the existing `library` and `activity` icons and the existing red/pink active treatment: **Library** (default) and **Gaming Wrapped**. It uses `.primary-nav`/`.primary-nav-link` and is deliberately separate from the Advanced dialog's `.nav-tab` tabs, so Guard/Network Path section state never affects primary navigation.
- **Library** returns to the main hub through the existing `returnToBaseWheel()` flow: nested wheel history is unwound, the base collection is restored, and the user's Wheel/Cards preference, selection, pins, filters, artwork caches, and settings are left untouched.
- **Gaming Wrapped** is a first-class shortcut to the existing `openWrapped()` synthetic-wheel experience (the same `get_play_history`/`get_imported_playtime` data, 12-item playtime/launch ordering, and informative empty-data message) — not a separate analytics dashboard. Repeated clicks while loading or already viewing are idempotent, stale async responses are ignored, and a backend failure shows an error while keeping Library active.
- Active state is derived from the real wheel context (`state.activeWheel`), not the last click: only the synthetic `Gaming Wrapped` wheel activates Wrapped; ordinary collections, Cards View, Random, and Timeline stay on Library. Keyboard `W`, Backspace, Escape, and the center-hub/back flow stay synchronized.
- Advanced, Settings, minimize, and close remain on the right. Guard/Network Path stay inside Advanced. The pill is centered by the three-column topbar grid (82 px desktop header, 52 px pill, 44 px buttons). At ≤1240 px it compacts to 42 px buttons; at ≤980 px labels hide and icons become 18 px with `aria-label`/`title` retained; at ≤760 px the sticky 68 px header uses 38 px icon buttons and compacts the Advanced label while keeping its accessible name; ≤600 px switches the grid to auto side columns to prevent overlap. `prefers-reduced-motion` disables the transitions.

### 🎬 Full-Screen Artwork & Living Covers
- **Living Wallpaper**: Hovering a game crossfades a fully decoded image across the complete window; wide fallback art keeps its aspect ratio over a color gradient.
- **Balanced Contrast**: A dark linear gradient protects wheel and card readability without blurring the artwork.
- **Living Covers**: Center ring features the game's official logo or artwork with adaptive atmosphere lighting.

### 📺 Modern Hero Card
- Sleek dark glass card embedded directly in the window showing:
  - Game title, genres, and synopsis.
  - Video trailer streaming: Steam HLS (`.m3u8`), direct MP4, or YouTube embeds.
  - **Zero Waste Cache Policy**: Videos are streamed online and never stored on disk. Image and logo caching enforces a strict **20 MB per-file limit** with 30-day TTL.

### 🎮 Wheel Navigation & Controls
- **GAMBLE Dice**: Click the center holographic dice (or press `Space`/`G`) to roll a random selection of games from your library.
- **Right-Click Context Menu**:
  - **Rescan Media**: Re-run the full media chain for the hovered game (Steam → Proxy → IGDB → SteamGridDB → Wikipedia → Local), clearing its failure cache.
  - **Fix Steam Match...**: Search **Steam / IGDB / SteamGridDB** in three tabs and pin the correct match (saved to `overrides.json`).
  - **Open File Location**: Open the game's executable or folder in Windows Explorer.
  - **Hide Game**: Remove unwanted items (persisted to `%APPDATA%\RadialLauncher\hidden.json`).
  - **Settings (Media Providers)...**: Configure IGDB / SteamGridDB / proxy keys and test them live.
- **Franchise Pop-Outs**: Related games group into one slice with a `+N` badge; hover to expand into sub-slices.
- **Timeline (`T`)**: View chronological release dates for a franchise.
- **Sort Order (`C`)**: Toggle alphabetical vs. chronological order.
- **Gaming Wrapped (`W`)**: Review your most-played Steam games.
- **Voice Commands (Hold `V`)**: Push-to-talk speech recognition to jump to any game.
- **Pagination**: Mouse wheel scrolls through pages (8 games per page).

---

## Requirements

- **OS**: Windows 10 (1809+) or Windows 11 (64-bit)
- **WebView2**: Microsoft Edge WebView2 Runtime (pre-installed on Windows 10/11); the installer warns when it is missing
- **Build only**: Rust stable (`cargo`), plus Inno Setup 6 to compile `Setup.exe`

---

## Getting Started

### Option A — Installer (recommended)
Run the single `Setup.exe` produced by `build.ps1`. It needs one administrator
prompt, installs the launcher plus the optional RadialGuard service/agent into
`%ProgramFiles%\RadialGuard`, and registers the Explorer **Open Radial Menu**
entries. Uninstalling through Windows Settings refuses to remove Guard while a
rollback journal is pending.

### Option B — Build from Source
Requires the [Rust toolchain](https://www.rust-lang.org/tools/install).

```powershell
# Clone the repository
git clone https://github.com/<you>/radial-launcher.git
cd radial-launcher

# Build the workspace, stage binaries to dist\stage, and (with Inno Setup 6)
# compile dist\Setup.exe:
.\build.ps1

# Or build/run directly with cargo:
cargo build --workspace --release
.\target\release\launcher-ui.exe
```

### Running Unit Tests
The suite (**535 automated tests**, all passing) covers pure wheel math geometry,
VDF parsing, name normalization and candidate generation, title sanity, the game
identity gate (Spacewar/480 + not-a-game verdicts), deduplication, Levenshtein
matching, IGDB/SteamGridDB selection, media failure caching, DPAPI credential
storage, AppID 480 rejection, the MediaResolver pipeline and fallback degradation,
data-schema round-trips against neutral fixtures, RadialGuard IPC/journal/policy
logic, and the user-mode Network Path engine (AEAD protocol, loopback relay,
SOCKS5 UDP, multipath simulation, adapter enumeration, and journaled host-route
ownership):

```powershell
cargo test --workspace --release
```

## Rust Workspace and Optional Game Guard

The whole application is the Rust workspace: shared core contracts, game discovery providers, media sources, the optional `RadialGuard` service and user agent, `guard-cli`, and the Tauri launcher. (The former C# implementation is preserved in the `archive/csharp-final` branch/tag for reference; see `docs/PARITY_REPORT.md` for the feature-by-feature migration map.) Game Guard is opt-in (technical opt-in in Advanced / `GameGuardEnabled` in `settings.json`) and requires the elevated installer (`Setup.exe`, which reuses `installer/install.ps1`) to deploy its service and interactive agent.

The mascot overlay was removed from the Rust launcher. No mascot window, Tauri command, feature flag, sound map, or mascot JavaScript/asset ships in `crates/launcher-ui`; the historical design notes under `docs/MASCOT-*.md` and `spikes/` are kept for reference only.

Media API keys (IGDB / SteamGridDB) come from, in increasing precedence: gitignored `crates/media/src/Secrets.rs` compile-time defaults (see `Secrets.example.rs`), the `RADIAL_IGDB_CLIENT_ID` / `RADIAL_IGDB_CLIENT_SECRET` / `RADIAL_STEAMGRIDDB_API_KEY` environment variables, or DPAPI-encrypted per-user settings. See [`docs/SECRETS.md`](docs/SECRETS.md) — public distribution must use the media proxy instead of embedding personal keys.

> **Anti-Cheat Warning:** Do not use Game Guard with games protected by kernel anti-cheat systems (such as **VALORANT / Riot Vanguard**) without explicit testing and approval.

Build and test the Rust workspace from the repository root:

```powershell
cargo build --workspace --release
cargo test --workspace --release
```

Inspect or manage Game Guard from the CLI (`guard-cli`):

```powershell
cargo run -p guard-cli -- status
cargo run -p guard-cli -- recover --dry-run
```

The elevated installer and user-run live checks are documented in `installer/install.ps1` and [`docs/BUILD_REPORTS/LIVE_CHECKLIST.md`](docs/BUILD_REPORTS/LIVE_CHECKLIST.md). Automated Rust tests do not replace those administrator and interactive desktop checks. Architecture and process-detection notes are in [`docs/GUARD_DESIGN.md`](docs/GUARD_DESIGN.md).

### Adaptive Bandwidth Guard (v3)

During an active game session, `guard-service` measures gateway, internet, and
game RTT and per-process ETW byte rates. When RTT degrades versus the idle
baseline, it proves causality by measurement: an upload throttle first, then a
temporary suspend for a proven download offender. Innocent apps are restored
immediately; confirmed actions are kept until the session ends and are then
rolled back. The game, anti-cheat, VPN/tunnel, audio, foreground, service, and
other-session processes are never candidates, and the launcher may receive only
a TCP-only throttle (never a suspend).

Tuning candidates (DSCP 46/8, `TcpAckFrequency=1`, `CPMinCores=100`) are
disabled unless `%ProgramData%\RadialGuard\tuning_gate.json` proves at least
three randomized A/B runs and ≥10% p95 improvement on this machine. The
calibration scripts and pending owner approvals are listed in
[`docs/BUILD_REPORTS/ADAPTIVE_CALIBRATION.md`](docs/BUILD_REPORTS/ADAPTIVE_CALIBRATION.md)
and [`docs/BUILD_REPORTS/PENDING_APPROVALS.md`](docs/BUILD_REPORTS/PENDING_APPROVALS.md).
No performance improvement is claimed until those reports contain numbers.

The adaptive Guard never kills a process, opens no handle to the game or
anti-cheat process, installs no kernel driver, performs no adapter reset, and
does not change game priority or affinity. It cannot fix ISP or Wi-Fi problems;
those are reported as external causes instead.

---

### User-Mode Network Path Engine (opt-in)

An independent user-mode network path engine is available **off by default**
(`network_path_engine` in Advanced / `features.json`). The main Launcher view
has one prominent accessible **Lower the Ping!** switch (`LowerPingEnabled` in
`settings.json`, stored by a field-scoped read-modify-write that preserves
unrelated settings and unknown keys; camelCase `lowerPingEnabled` over IPC).
The main-view note is explicit that the feature is experimental: it currently
runs only a safe local simulation and diagnostics, does **not** route game
traffic, and does **not** guarantee lower ping. No ping reduction has been
demonstrated.

- **On:** one transactional backend command (`set_lower_ping_enabled`)
  persists only `LowerPingEnabled: true`, verifies it, then enables only
  `network_path_engine` (preserving unrelated settings, every other feature
  flag, and unknown keys), verifies it, and returns authoritative state. If the
  second write fails, only `LowerPingEnabled` is rewritten to its previous value
  and verified; rollback failures are reported separately and the UI re-reads
  authoritative state and shows the inconsistent/degraded condition. The
  switch updates its display only after backend confirmation and never
  applies/restores routes, writes profiles/secrets, changes Guard state, or
  requests elevation.
- **Off:** the same transaction persists only `LowerPingEnabled: false` and
  stops the loopback simulator through the ungated sync stop helper; other
  flags and Guard state stay untouched, routes are never auto-restored
  (remaining owned routes are noted and can be restored from
  **Advanced → Network Path**).
- **Concurrency guarantees and limits:** every cooperating Radial Launcher
  process that reads or writes `settings.json`/`features.json` shares a
  cross-process Windows named mutex keyed by the canonical data directory
  (`Local\RadialLauncher.SettingsTx.<sha256>`) and then an in-process mutex;
  lock order is cross-process mutex → in-process transaction mutex → artwork
  configuration lock (credentials only) → `json_store` per-path mutex →
  `{path}.lock` sidecar. The OS mutex is released automatically if a process
  dies (a waiter observes `WAIT_ABANDONED`) and waits are bounded (10 s, clear
  busy error). Every write updates only the named fields inside the existing
  JSON object under the store's per-file lock and atomic replace, so
  concurrent unrelated updates from separate processes are not lost or
  overwritten by stale snapshots. Cross-file Lower the Ping! persistence is
  serialized best-effort compensation rather than a single disk-atomic
  transaction: a crash between the two files leaves a detectable degraded state
  (ON shown only when both flags are on) that toggling Off then On recovers;
  non-cooperating external editors do not take the mutex, though each
  read-modify-write still holds the per-file lock. Genuine separate-OS-process
  tests (spawned child processes, pipe handshakes, isolated temp data dirs)
  cover ON/OFF races, unrelated feature/settings updates, fault-injected
  rollback, 3-process updates, process termination/abandoned mutex, timeouts,
  separate data directories, equivalent path aliases, and restart/recovery.
  See `docs/NETWORK_PATH_ENGINE_REPORT.md` section 4.1 for the writer table,
  lock ordering, and test evidence.
- **After a successful game launch** (`ShellExecuteW` behavior, targets, args
  and working directories are unchanged): a detached helper does nothing when
  both settings are off. Guard `GameStarted` is sent only when
  `game_guard_enabled` is true (once, with the configured Guard profile and
  basename `.exe` hint) — `lower_ping_enabled` never enables or notifies Guard.
  Independently, when `lower_ping_enabled` is true with
  `network_path_engine` on, the helper starts the deterministic loopback
  reference simulation (fixed seed `1`, single-best scheduling) through the
  same gated validation. Neither helper's failure prevents the other; failures
  are non-secret log lines and never block/fail the launch. The simulation
  stays active until turned off, stopped in Advanced, or the launcher restarts
  (no game-exit hook). No routes/profiles/secrets/adapters/DNS/firewall are
  touched.

The **Advanced** dialog (collapsed by default) retains Guard controls
(profile, Start/Stop, preview/dry-run, metrics), Network Path controls
(loopback simulator, read-only Windows adapter discovery, explicit host-route
`/32`/`/128` preview with token + elevation check + fsynced journal before
creation, ungated explicit restore, diagnostics), and the technical opt-in
checkboxes. No interception, packet capture, driver, injection, hooking,
DNS/firewall/adapter/default-route change, or game-launch modification is
involved; live multipath and custom remote peers are intentionally unavailable,
FEC is disabled, and no guaranteed ping reduction is claimed. Direct/SOCKS5
protocol and relay primitives are tested at crate level and are not
automatically wired into live game traffic. See
[`docs/NETWORK_PATH_ENGINE_DESIGN.md`](docs/NETWORK_PATH_ENGINE_DESIGN.md),
[`docs/NETWORK_PATH_ENGINE_REPORT.md`](docs/NETWORK_PATH_ENGINE_REPORT.md), and
[`docs/SECRETS.md`](docs/SECRETS.md) for SOCKS5 credential storage.

---

## Command Line Usage

| Command | Action |
|---|---|
| `launcher-ui.exe` | Open the main games radial hub (runs game discovery) |
| `launcher-ui.exe --open <path>` | Open a folder, shortcut, or group configuration file |
| `launcher-ui.exe --help` | Show command-line usage |
| `launcher-ui.exe --version` | Show the application version |
| `launcher-ui.exe --rescan` | Full re-scan of all 10 game providers on startup (default behavior) |
| `launcher-ui.exe --generate` | Run full game discovery scan, rewrite `library.json`, and exit |
| `launcher-ui.exe <folder>` | Open wheel for executables inside a specific directory |
| `launcher-ui.exe <group.json>`| Open wheel from a custom JSON group definition (a folder containing `radial.json` works too) |
| `launcher-ui.exe --install` | Add "Open Radial Menu" to Windows Explorer folder right-click (HKCU, no admin) |
| `launcher-ui.exe --uninstall` | Remove Explorer right-click integration |

---

## Keyboard & Mouse Shortcuts

- **Left Click**: Launch selected slice / Activate center dice.
- **Right Click on Slice**: Open context menu (Fix Match, Open Location, Hide Game, Settings).
- **Right Click on Empty Space / Esc**: Close launcher.
- **Mouse Wheel / PageUp / PageDown**: Switch wheel pages.
- **1 – 9 / Arrow Keys + Enter**: Keyboard navigation and launching.
- **Space / G**: Roll the GAMBLE dice.
- **T**: Franchise timeline.
- **C**: Toggle chronological sorting.
- **W**: Open Gaming Wrapped.
- **V (Hold)**: Voice command (say game name).

---

## Configuration & Storage Layout

All user configuration, logs, and caches are kept cleanly in `%APPDATA%\RadialLauncher\`:

```
%APPDATA%\RadialLauncher\
├── library.json                 # Cached list of all discovered games (schema v2: {schema, games})
├── overrides.json               # Manual matches from Fix Match (Steam/IGDB/SteamGridDB) — highest priority
├── hidden.json                  # List of hidden game IDs
├── settings.json                # User settings (incl. LowerPingEnabled, DisplayMode; secrets DPAPI-encrypted)
├── games.json                   # Manual user-defined games
├── steam_resolution_cache.json  # Cached Steam store searches
├── cache_failures.json          # Per (game, source) failure cache: not-found 7d, network/429 24h
├── network_path.json            # Opt-in Network Path config (schema v1; secret refs only)
├── network_path_secrets.json    # Network Path SOCKS5 credentials (current-user DPAPI)
├── network_path_routes.json     # Network Path owned-route journal (fsynced)
├── logs\                        # Discovery + media_lookup logs
└── Cache\
    └── images\                  # Cached hero wallpapers & logos (<= 20 MB each, 30-day TTL)
```

---

## Modular Architecture & Source Structure

Radial Launcher is built with clean architecture, strict SOLID principles, and low-token AI comprehensibility. See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) and [`AGENTS.md`](AGENTS.md) for architectural deep-dives.

```
RadialLauncher/
├── AGENTS.md                    # Quick orientation guide for AI agents
├── build.ps1                    # Release build: Rust workspace + dist\Setup.exe staging
├── Cargo.toml / Cargo.lock      # Rust workspace definition
├── assets/                      # Shared data files (name filters, store data) and app icon
├── crates/
│   ├── core/                    # Pure domain logic: models, naming, VDF parsing, wheel math, Guard policy/journal
│   ├── discovery/               # 10 game launcher providers + dedup + library.json cache
│   ├── media/                   # MediaResolver pipeline (Steam → Proxy → IGDB → SteamGridDB → Wikipedia → Local), caches, DPAPI-era credential defaults
│   ├── network-path/            # User-mode Network Path engine (relay, protocol, multipath, adapters/routes)
│   ├── ipc/                     # Framed Named Pipe protocol (launcher ↔ agent ↔ service)
│   ├── guard-service/           # RadialGuard Windows service (LocalSystem, ETW, journaled actuators)
│   ├── guard-agent/             # User-session agent: game detector, tray, session context
│   ├── guard-cli/               # RadialGuard command-line client
│   └── launcher-ui/             # Tauri 2 shell + static JS UI (ui/), tray/hotkey, voice, gamepad, sounds
├── installer/                   # RadialSetup.iss (single Setup.exe) + install.ps1 / uninstall.ps1
├── tests/
│   └── fixtures/                # Neutral JSON fixtures shared by the Rust test suites
└── docs/                        # ARCHITECTURE.md, CODEMAP.md, PARITY_REPORT.md, GUARD_DESIGN.md, NETWORK_PATH_ENGINE_*.md, build reports
```

---

## License

MIT License. Free for personal and open-source use.
