# Radial Launcher

A radial, emote-wheel-style game and app launcher for Windows, written in Rust
with a Tauri 2 shell (WebView2) and a framework-free static JS UI. Open it and
your library appears as a wheel of slices around a center hub; point at a slice
to preview artwork, synopsis, and trailers, click to launch, or roll the dice.

[![CI](https://github.com/Basem321/Game_Launcher123/actions/workflows/ci.yml/badge.svg)](https://github.com/Basem321/Game_Launcher123/actions/workflows/ci.yml)
![platform](https://img.shields.io/badge/platform-Windows%2010%2F11-lightgrey)
![Rust](https://img.shields.io/badge/Rust-Tauri%202-orange)
![license](https://img.shields.io/badge/license-MIT-green)

Status labels used in this repository: **BUILT** (code exists and compiles),
**AUTO-TESTED** (covered by automated tests that need no network, real games,
real accounts, or admin), **LIVE-PENDING** (needs an owner-run live check),
**BLOCKED-OWNER** (needs an owner asset, account, or approval), **NOT DONE**.
See [`docs/STATUS.md`](docs/STATUS.md) for the live status matrix.

> **Lower the Ping! is experimental and no ping improvement is claimed.**
> No ping improvement is claimed until `lower_ping_results.json` contains
> owner-run measurements.

## Features

### Game discovery
Ten read-only providers with zero hardcoded paths or titles: Steam
(`libraryfolders.vdf` + `appmanifest_*.acf`), Epic Games Store, GOG Galaxy,
Xbox App / Microsoft Store, EA Desktop / Origin, Ubisoft Connect, Battle.net,
Windows registry uninstall keys, a dynamic folder/shortcut scanner
(`FolderScanProvider`, `.lnk` and `.url`), and manual entries. Results are
cached in `library.json` (schema v2) and deduplicated by source priority.
Name cleaning is data-driven (`assets/data/name_filters.json`), Steam matching
uses Levenshtein similarity and rejects Spacewar (AppID 480) everywhere, and
**Fix Match** lets you pin a Steam / IGDB / SteamGridDB match into
`overrides.json`.

### Artwork and media (works with zero API keys)
- **Keyless Steam ladder:** portrait `library_600x900.jpg` → `capsule_616x353.jpg`
  → `header.jpg`; wide hero `library_hero.jpg` → first three
  `screenshots[].path_full` → `background_raw` → `page_bg_generated_v6b.jpg` →
  `header.jpg`; logo `logo.png`. Every candidate is validated (HTTP 200, image
  magic bytes, width ≥ 1280 and aspect ratio ≥ 1.3 for wide, 20 MB cap) and
  cached under `artwork/hero/`.
- **Designed backdrops:** when no wide art validates, the UI shows a blurred
  portrait, the icon/logo on an accent + deterministic-hue gradient, or an
  initials tile — never a bare empty backdrop.
- **Non-Steam local art:** Xbox `MicrosoftGame.Config` assets and `.url`
  `IconFile` entries, validated and path-traversal-safe.
- **Pacing and retry:** 429/5xx/network/invalid failures back off 2 → 5 → 15
  minutes (capped at 1 hour, honoring `Retry-After`); only a definitive
  404/410 is remembered for 24 hours. A spacing limiter prevents bursts.
- **Optional enrichment:** media proxy (Cloudflare Worker in `proxy/`), IGDB,
  SteamGridDB, and Wikipedia fill gaps when configured; keys are never required
  and are stored DPAPI-encrypted. See
  [`docs/ZERO_API_KEY_EXPERIENCE.md`](docs/ZERO_API_KEY_EXPERIENCE.md) and
  [`docs/PROXY.md`](docs/PROXY.md).
- **Media health:** `launcher-ui.exe --media-health` prints a read-only JSON
  summary (counts, cache/retry state, provider booleans).

### Wheel, cards, and hero view
- **Wheel** with franchise pop-outs, timeline (`T`), sort toggle (`C`), pages
  (8 games per page), GAMBLE dice (`Space`/`G`), voice push-to-talk (`V`), and
  Gaming Wrapped (`W`).
- **Cards view** with search, sorting, last-played filters, collections, and
  pin/unpin; the last-used mode persists in `settings.json`.
- **Top bar** with two destinations — **Library** and **Gaming Wrapped** — plus
  Advanced, Settings, minimize, and close.
- **Hero backdrop** streaming trailers (Steam HLS, MP4, YouTube) without
  writing video to disk; images/logos are cached with a 20 MB per-file cap.
- **Advanced** dialog (collapsed by default) holds Guard and Lower the Ping!
  technical controls and recovery actions.

### Game Guard (optional)
An optional Windows service (`guard-service`, LocalSystem) plus a user-session
agent (`guard-agent`) and CLI (`guard-cli`). During an active game session the
Adaptive Bandwidth Guard measures gateway/internet/game RTT and per-process ETW
byte rates, proves causality by measurement (upload throttle, then a temporary
suspend for a proven download offender), and rolls everything back LIFO at
session end. The game and anti-cheat processes are never opened, suspended,
throttled, or re-prioritized; nothing is ever killed; no kernel driver is
installed. Tuning (DSCP, `TcpAckFrequency`, `CPMINCORES`) stays disabled until
`%ProgramData%\RadialGuard\tuning_gate.json` proves at least three randomized
A/B runs and ≥10% p95 improvement on this machine. See
[`docs/GUARD_DESIGN.md`](docs/GUARD_DESIGN.md).

### Lower the Ping! (opt-in, experimental)
The main view has one accessible **Lower the Ping!** switch. It is honest about
what it does:

- **Local mode (default):** a safe loopback simulation and diagnostics. It does
  **not** route game traffic and does not guarantee lower ping.
- **Remote relay (opt-in `lower_ping_remote`):** an authenticated relay server
  (`radial-relay`, X25519 + HKDF-SHA256 + XChaCha20-Poly1305, allowlisted
  clients, destination policy, rate/session limits) with link import
  (`radial-relay://KEY@host:port`), fingerprint confirmation, and an A/B
  measurement command (`launcher-ui.exe --lower-ping-ab <host:port>`) that
  appends owner-run results to `lower_ping_results.json`.
- **Wintun steering (opt-in `lower_ping_steering`):** a separate elevated
  helper (`lower-ping-helper`, `crates/steering`) that steers IPv4 UDP traffic
  through the relay, fails open to direct routing on any error, and journals
  its `/32` host routes before applying them. Steering needs the `RadialGuard`
  service running (Guard is the designed source of game UDP endpoints); without
  it the UI shows **Needs Guard**, never Active. Routes are restored on game
  exit, Stop, helper crash, and launcher exit. `wintun.dll` (0.14.1, SHA-256
  pinned and verified against the official archive) is Authenticode-verified at
  build and load time.
- **Anti-cheat policy:** detected anti-cheat providers require explicit
  per-game consent stored in `lower_ping_remote.json`; a corrupt consent store
  fails closed for detected games. Guard treats the helper and relay as tunnel
  owners it must never touch.
- **Forbidden by design:** kernel drivers, WinDivert, WFP callouts, DLL
  injection, game-memory access, game-process handles, default-route/DNS/
  firewall changes, and process kills.

Design: [`docs/LOWER_PING_DESIGN.md`](docs/LOWER_PING_DESIGN.md). Relay hosting
steps: [`docs/RELAY_SETUP.md`](docs/RELAY_SETUP.md). Owner-run checks:
[`docs/LIVE_CHECKLIST.md`](docs/LIVE_CHECKLIST.md).

### Conservative auto-update
Built behind `auto_update.json` (`auto_update_check` defaults to `false`):
Ed25519-signed manifest verified against `assets/data/update_pubkey.txt`
(placeholder `REPLACE_ME` refuses to run), SHA-256-checked installer, explicit
confirmation before download, staging under `updates/current/Setup.exe`, and
`updates/previous/Setup.exe` for rollback. Nothing installs or executes
silently. See [`docs/AUTO_UPDATE_DESIGN.md`](docs/AUTO_UPDATE_DESIGN.md).

## Requirements

- Windows 10 (1809+) or Windows 11 (64-bit) with the Microsoft Edge WebView2
  Runtime (pre-installed on Windows 10/11).
- Build only: Rust stable, Node.js 22 (JavaScript contract tests), and Inno
  Setup 6 to compile `Setup.exe`.

## Getting started

```powershell
git clone https://github.com/Basem321/Game_Launcher123.git
cd Game_Launcher123
```

- **Installer:** run `dist\Setup.exe` produced by `build.ps1`. It needs one
  administrator prompt, installs the launcher plus the optional RadialGuard
  service/agent, and registers the Explorer **Open Radial Menu** entries.
- **Build from source:**

  ```powershell
  .\build.ps1                 # workspace build, dist\stage\, and dist\Setup.exe
  cargo build --workspace --release
  .\target\release\launcher-ui.exe
  ```

- **Run the checks** (same gates as CI; counts are tracked in
  [`docs/STATUS.md`](docs/STATUS.md), not typed here):

  ```powershell
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace --release
  node --test tools/test-*.mjs
  node tools/check-doc-links.mjs
  node tools/gen-unsafe-inventory.mjs --check
  powershell -ExecutionPolicy Bypass -File .\tools\check-line-limits.ps1
  ```

## Command line

| Command | Action |
|---|---|
| `launcher-ui.exe` | Open the radial hub (rescans on start) |
| `launcher-ui.exe --open <target>` / `launcher-ui.exe <folder-or-file>` | Open the wheel for a folder, shortcut, or `radial.json` group |
| `launcher-ui.exe --generate` | Rescan games, rewrite `library.json`, exit |
| `launcher-ui.exe --media-health` | Print read-only media/artwork/retry JSON |
| `launcher-ui.exe --self-test` | Print read-only JSON self-test and exit |
| `launcher-ui.exe --lower-ping-ab <host:port> [--samples N]` | Owner-run direct-vs-relay UDP echo measurement |
| `launcher-ui.exe --install` / `--uninstall` | Add/remove Explorer "Open Radial Menu" (HKCU) |
| `launcher-ui.exe --help` / `--version` | Show usage or version |

## Keyboard and mouse

Left click launches the selected slice or activates the center dice; right
click opens the context menu (Rescan Media, Fix Match, Open File Location, Hide
Game, Settings) or closes the launcher on empty space. Mouse wheel / PageUp /
PageDown switch pages; `1`–`9` and arrow keys navigate; `Space`/`G` roll the
dice; `T` opens the timeline; `C` toggles sort; `W` opens Gaming Wrapped; hold
`V` for voice commands; `Esc` closes.

## Data layout

All user data lives under `%APPDATA%\RadialLauncher\`:

```
library.json                  discovered games (schema v2)
games.json / hidden.json      manual entries / hidden game ids
overrides.json                pinned Fix Match results
settings.json                 settings (LowerPingEnabled, DisplayMode; secrets DPAPI-wrapped)
features.json                 feature flags (core flags locked on)
auto_update.json              auto-update preferences (check-only by default)
guard.json                    per-user Guard preferences
keys.json                     DPAPI-encrypted provider keys (optional)
cache_failures.json           per (game, source) failure cache
steam_resolution_cache.json   cached Steam store searches
network_path.json             Network Path config (secret refs only)
network_path_secrets.json     SOCKS5 credentials (current-user DPAPI)
network_path_routes.json      owned-route journal (fsynced)
lower_ping_remote.json        remote peers + per-game anti-cheat consent
lower_ping_client_secret.json DPAPI client identity
lower_ping_results.json       owner-run A/B measurement records
artwork/hero/                 validated hero cache + sidecars + retry state
Cache/images/                 cached images and logos (<= 20 MB each)
logs/                         discovery and media_lookup logs
```

Guard data (`config.json`, `catalog.json`, `profiles.json`, `journal.json`,
`adaptive_memory.json`, `tuning_gate.json`) lives under
`%ProgramData%\RadialGuard\` and is ACL-protected.

## Documentation

| Document | Contents |
|---|---|
| [`docs/STATUS.md`](docs/STATUS.md) | Status matrix, gates, generated test counts |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Crates, data pipeline, invariant contracts |
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Architecture and owner decisions |
| [`docs/EVIDENCE.md`](docs/EVIDENCE.md) | Automated evidence and owner-run measurements |
| [`docs/UNSAFE_INVENTORY.md`](docs/UNSAFE_INVENTORY.md) | Generated list of every `unsafe` occurrence (`tools/gen-unsafe-inventory.mjs`) |
| [`docs/LIVE_CHECKLIST.md`](docs/LIVE_CHECKLIST.md) | Owner-run checks and approval log |
| [`docs/LOWER_PING_DESIGN.md`](docs/LOWER_PING_DESIGN.md) | Relay, remote mode, steering helper, consent |
| [`docs/GUARD_DESIGN.md`](docs/GUARD_DESIGN.md) | Game Guard and Adaptive Bandwidth Guard v3 |
| [`docs/AUTO_UPDATE_DESIGN.md`](docs/AUTO_UPDATE_DESIGN.md) | Conservative auto-update design |
| [`docs/ZERO_API_KEY_EXPERIENCE.md`](docs/ZERO_API_KEY_EXPERIENCE.md) | Keyless artwork ladder and fallbacks |
| [`docs/SECRETS.md`](docs/SECRETS.md) | Key storage and distribution rules |
| [`docs/PROXY.md`](docs/PROXY.md) / [`proxy/README.md`](proxy/README.md) | Media proxy |
| [`docs/RELAY_SETUP.md`](docs/RELAY_SETUP.md) | Hosting `radial-relay` |
| [`docs/RELEASING.md`](docs/RELEASING.md) | Release workflow, signing, manifests |
| [`docs/CODEMAP.md`](docs/CODEMAP.md) | Generated Rust source map |
| [`AGENTS.md`](AGENTS.md) | Orientation guide for AI agents |

## License

MIT License. See [`LICENSE`](LICENSE). Third-party notices are in
[`docs/NOTICE.md`](docs/NOTICE.md).
