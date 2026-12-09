# Radial Launcher

A high-performance, emote-wheel-style game and app launcher for Windows (C# / .NET 8 / WPF). Open the launcher and a sleek radial wheel appears at your cursor: your active library stays in the center, and every discovered game is a slice around it. Point at a slice to preview trailers, synopsis, and cinematic wallpapers, click to launch, or roll the dice.

![platform](https://img.shields.io/badge/platform-Windows%2010%2F11-lightgrey)
![.NET](https://img.shields.io/badge/.NET-8.0%20WPF-purple)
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
- **Instant UI + Non-Blocking Background Scan**: Instant startup from cache with automatic background discovery of newly added or downloaded games.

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
- `RadialLauncher.exe --media-report` writes a per-game source and candidate report under `%APPDATA%\RadialLauncher\logs`.

### 🎬 Full-Screen Artwork & Living Covers
- **Living Wallpaper**: Hovering a game crossfades a fully decoded image across the complete window; wide fallback art keeps its aspect ratio over a color gradient.
- **Balanced Contrast**: A dark linear gradient protects wheel and card readability without blurring the artwork.
- **Living Covers**: Center ring features the game's official logo or artwork with adaptive atmosphere lighting.

### 📺 WebView2 Modern Hero Card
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
- **Runtime**: [.NET 8.0 Desktop Runtime (x64)](https://dotnet.microsoft.com/download/dotnet/8.0)
- **WebView2**: Microsoft Edge WebView2 Runtime (pre-installed on Windows 10/11)

---

## Getting Started

### Option A — Prebuilt Executable
1. Download `RadialLauncher.exe` from the latest release.
2. Run `RadialLauncher.exe`:
   - **First launch may take 30-60 seconds** while Windows Defender scans the single-file bundle; subsequent launches open in ~3 seconds.
   - On first launch, a progress bar scans all launchers, folders, and desktop shortcuts.
   - Discovered games are cached in `%APPDATA%\RadialLauncher\library.json` for zero-lag subsequent launches.

### Option B — Build from Source
Requires the [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0).

```powershell
# Clone the repository
git clone https://github.com/<you>/radial-launcher.git
cd radial-launcher

# Build single-file executable using PowerShell build script
.\build.ps1
# Output: .\RadialLauncher.exe (~2.5 MB)

# Or build via dotnet CLI
dotnet build RadialLauncher.csproj -c Release
```

### Running Unit Tests
The test suite includes **260 automated xUnit tests** (C#) and **237 Cargo tests** (Rust workspace), all passing in the current working tree, covering pure wheel math geometry, architecture dependency guard rules via reflection, VDF parsing, name normalization and candidate generation, title sanity, the game identity gate (Spacewar/480 + not-a-game verdicts), deduplication, Levenshtein matching, IGDB/SteamGridDB selection, media failure caching, secret masking/DPAPI behavior, AppID 480 rejection, MediaResolver pipeline and fallback degradation, live machine discovery, and RadialGuard IPC/journal/policy/UI logic:

```powershell
dotnet test -c Release
```

## Rust Workspace and Optional Game Guard

The repository also contains a Windows Rust workspace with shared core contracts, game discovery providers, media sources, the optional `RadialGuard` service and user agent, `guard-cli`, and a Tauri launcher. The C# launcher remains the default UI. Game Guard is opt-in in launcher settings and requires the elevated installer (`installer/install.ps1`) to deploy its service and interactive agent.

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

## Command Line Usage

| Command | Action |
|---|---|
| `RadialLauncher.exe` | Open the main games radial hub (launches background discovery) |
| `RadialLauncher.exe --demo` | Launch demo wheel with Windows system utilities |
| `RadialLauncher.exe --open <path>` | Open a folder or group configuration file |
| `RadialLauncher.exe --help` | Show command-line usage |
| `RadialLauncher.exe --version` | Show the application version |
| `RadialLauncher.exe --rescan` | Force a full re-scan of all 10 game providers on startup |
| `RadialLauncher.exe --generate` | Run full game discovery scan and exit |
| `RadialLauncher.exe --media-report` | Re-run the media chain for every local title and write `logs\media-report.md` |
| `RadialLauncher.exe <folder>` | Open wheel for executables inside a specific directory |
| `RadialLauncher.exe <group.json>`| Open wheel from a custom JSON group definition (see `examples\example.json`) |
| `RadialLauncher.exe --install` | Add "Open Radial Menu" to Windows Explorer folder right-click (HKCU, no admin) |
| `RadialLauncher.exe --uninstall` | Remove Explorer right-click integration |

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
├── settings.json                # User settings (IGDB / SteamGridDB / proxy; secrets DPAPI-encrypted)
├── games.json                   # Manual user-defined games
├── steam_resolution_cache.json  # Cached Steam store searches
├── cache_failures.json          # Per (game, source) failure cache: not-found 7d, network/429 24h
├── logs\                        # Discovery + media_lookup logs, media-report.md
└── Cache\
    └── images\                  # Cached hero wallpapers & logos (<= 20 MB each, 30-day TTL)
```

---

## Modular Architecture & Source Structure

Radial Launcher is built with clean architecture, strict SOLID principles, and low-token AI comprehensibility. See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) and [`AGENTS.md`](AGENTS.md) for architectural deep-dives.

```
RadialLauncher/
├── AGENTS.md                    # Quick orientation guide for AI agents
├── Directory.Build.props        # Centralized build configuration (ArtifactsOutput, LangVersion=latest)
├── build.ps1                    # Release single-file publish script
├── RadialLauncher.csproj        # .NET 8 WPF project file
├── assets/                      # Static web assets (hero.html), sounds, name filters, app icon
├── crates/                      # Rust workspace: core, discovery, media, Guard, CLI, and Tauri UI
├── docs/                        # Architecture guides, CODEMAP.md, refactor plan, screenshots
├── src/
│   ├── Core/                    # Pure domain logic (0 WPF, 0 Registry, 0 Drawing dependencies)
│   │   ├── Abstractions/        # IGameProvider, IMediaSource, IMediaCache, IFailureCache, ISecretStore...
│   │   ├── Models/              # DetectedGame, MediaQuery, MediaResult, OverrideEntry...
│   │   ├── Naming/              # NameCleaner, NameNormalizer, NameCandidateGenerator, TitleSanity
│   │   ├── Parsing/             # VdfParser
│   │   └── Wheel/               # WheelGeometry (pure angle/hit-testing math), WheelPaginator
│   ├── Discovery/               # Local game scanner and deduplication engine
│   │   ├── Providers/           # 10 game launcher providers (Steam, Epic, GOG, Xbox, EA...)
│   │   └── Support/             # DriveHelper
│   ├── Media/                   # Artwork, videos, and metadata resolution
│   │   ├── MediaResolver.cs     # Open/Closed IMediaSource pipeline orchestrator
│   │   ├── Identity/            # SteamIdResolver & SteamIdResolutionService
│   │   ├── Sources/             # Steam, Proxy, IGDB, SteamGridDB, Wikipedia media sources
│   │   ├── Caching/             # MediaFailureCache (TTL failure tracking)
│   │   └── Reporting/           # MediaLookupDiagnostics & MediaReportService
│   ├── Infrastructure/          # Platform and operating system integrations
│   │   ├── Audio/               # SoundService & Voice
│   │   ├── Graphics/            # BackgroundArtworkService & LocalFallbackSource
│   │   ├── Settings/            # AppSettings (DPAPI-encrypted keys) & Secrets
│   │   ├── Storage/             # OverrideRepository, WheelConfigLoader, PlaytimeTracker, AppPaths
│   │   └── Windows/             # Native P/Invoke, ShellIntegration, ProcessLauncher, ShortcutResolver
│   └── App/                     # Presentation layer and application startup
│       ├── Program.cs           # Minimal entry point (15 lines) delegating to CompositionRoot
│       ├── CompositionRoot.cs   # Pure constructor-injected service composition root
│       ├── Config.cs            # Backward-compatible static delegating facade
│       ├── Theming/             # ColorHelper & UITheme
│       └── Views/               # RadialWindow, WheelView, HeroCardView, BackgroundTransitionManager...
└── tests/
    └── RadialLauncher.Tests/    # 260 automated xUnit tests (Core, Discovery, Media, Infrastructure, Guards)
```

---

## License

MIT License. Free for personal and open-source use.
