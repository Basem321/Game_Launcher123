# Radial Launcher

A radial, emote-wheel-style game and app launcher for Windows, written in Rust
with a Tauri 2 shell (WebView2) and a framework-free static JS UI. Open it and
your library appears as a wheel of slices around a center hub; point at a slice
to preview artwork, synopsis, and trailers, click to launch, or roll the dice.

**100% local and $0 cost:** the entire app runs locally with **zero VPS**,
**zero kernel drivers**, **zero paid services**, and **zero required API
keys**. There is no remote relay server and no paid code-signing certificate.
IGDB metadata and artwork come from a small free-plan Cloudflare Worker
(`proxy/`) that holds the provider secrets, so the launcher itself needs no
keys; if the Worker is off or unreachable, keyless sources take over.

[![CI](https://github.com/Basem321/Game_Launcher123/actions/workflows/ci.yml/badge.svg)](https://github.com/Basem321/Game_Launcher123/actions/workflows/ci.yml)
![platform](https://img.shields.io/badge/platform-Windows%2010%2F11-lightgrey)
![Rust](https://img.shields.io/badge/Rust-Tauri%202-orange)
![license](https://img.shields.io/badge/license-MIT-green)

Status labels used in this repository: **BUILT** (code exists and compiles),
**AUTO-TESTED** (covered by automated tests that need no network, real games,
real accounts, or admin), **LIVE-PENDING** (needs an owner-run live check),
**BLOCKED-OWNER** (needs an owner asset, account, or approval), **NOT DONE**.
See [`docs/STATUS.md`](docs/STATUS.md) for the live status matrix.

> **No base ISP or server ping improvement is claimed.** `Lower the Ping!`
> is a local **Local Anti-Spike Mode** switch that coordinates with RadialGuard
> to reduce local ping spikes, jitter, and bufferbloat caused by background
> apps on the same PC.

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
- **IGDB first via the online media service:** game titles (plus the Steam
  AppID when known) are sent to the free-plan Cloudflare Worker in `proxy/`,
  which holds the IGDB/SteamGridDB keys and returns normalized metadata, a
  portrait cover and wide artwork. Resolved IGDB/SteamGridDB ids are stored in
  `media_ids.json` so later runs only fetch by id. No key ever ships in the
  launcher and there is no key dialog.
- **Per-field best image:** portrait and wide art are chosen across IGDB,
  SteamGridDB and Steam by validated resolution and aspect ratio (portrait
  ≥200×300 and taller than wide; wide ≥1280 px and ratio ≥1.3). Low-resolution
  images are never stretched fullscreen.
- **Keyless Steam fallback:** when the Worker is off, has no match, or has no
  usable art, Steam still supplies metadata/video and the keyless CDN ladder:
  portrait `library_600x900.jpg` → `capsule_616x353.jpg` → `header.jpg`; wide
  hero `library_hero.jpg` → first three `screenshots[].path_full` →
  `background_raw` → `page_bg_generated_v6b.jpg` → `header.jpg`; logo
  `logo.png`. Wikipedia is the last remote fallback. Every candidate is
  validated (HTTP 200, image magic bytes, dimensions, 20 MB cap) and cached
  under `artwork/hero/`.
- **Privacy toggle:** Settings → *Use online media service* (default on)
  discloses that game titles are sent to the media service to fetch artwork
  and info; off means keyless sources only. A random install id is sent as a
  rate-limit hint and can be reset in Settings.
- **Designed backdrops:** when no wide art validates, the UI shows a blurred
  portrait, the icon/logo on an accent + deterministic-hue gradient, or an
  initials tile — never a bare empty backdrop.
- **Non-Steam local art:** Xbox `MicrosoftGame.Config` assets and `.url`
  `IconFile` entries, validated and path-traversal-safe.
- **Pacing and retry:** 429/5xx/network/invalid failures back off 2 → 5 → 15
  minutes (capped at 1 hour, honoring `Retry-After`); only a definitive
  404/410 is remembered for 24 hours. Worker calls use short timeouts,
  jittered retries and a 10-minute circuit breaker; any failure fails open to
  keyless sources. Transient resolver failures are cached for at most 2 hours.
- **Attribution:** IGDB and SteamGridDB are credited in Settings → *About &
  Attribution* and in the hero view wherever their data or art is shown. See
  [`docs/PROXY.md`](docs/PROXY.md) and
  [`docs/ZERO_API_KEY_EXPERIENCE.md`](docs/ZERO_API_KEY_EXPERIENCE.md).
- **Media health:** `launcher-ui.exe --media-health` prints a read-only JSON
  summary (counts, cache/retry state, online-service booleans).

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
- **Cinematic Experience** (progressive CSS/JS enhancement, toggleable via
  Settings → *Cinematic effects*, default on): subtle 2.5D parallax on the
  existing backdrop/ambient layers, gentle card hover tilt on precision
  pointers, restrained ambient lighting using live accent tokens, 6 fixed
  atmospheric motes, and smooth view/selection transitions — zero WebGL or
  extra artwork fetches, Wheel and Details Panel stay fixed, and Reduced
  Motion / hidden windows pause effects automatically. See
  [`docs/CINEMATIC_EXPERIENCE_DESIGN.md`](docs/CINEMATIC_EXPERIENCE_DESIGN.md).
- **Advanced** dialog (collapsed by default) holds Guard controls and read-only
  Network Path diagnostics.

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

### Lower the Ping! — Local Anti-Spike Mode (opt-in)
The main view has one accessible **Lower the Ping!** switch. It is a local
switch only and is honest about what it does:

- **Local coordination:** while `RadialGuard` is running, it can reduce ping
  spikes, jitter, and bufferbloat caused by background apps on this PC. It does
  **not** lower base ISP or server routing ping and uses no remote relay, VPS,
  kernel driver, packet interception, route change, or traffic simulation.
- **Truthful states:** `Off`, `Needs Guard`, `Active (Local Anti-Spike)`,
  `Degraded`, and `Blocked by anti-cheat policy`. `Active` is shown only when
  the switch is on, the diagnostics flag is on, and the `RadialGuard` service
  is running.
- **Read-only local diagnostics:** Advanced → Network Path lists Windows IP
  Helper adapters, shows local spike warnings (Wi-Fi, VPN/tunnel, multiple
  adapters, background traffic), and reports the local RTT/jitter/loss probe
  status (`not_run`; the launcher never sends probes). Legacy diagnostic files
  are presence-checked only and never parsed or written.
- **Anti-cheat policy:** detected anti-cheat providers require explicit
  per-game consent (acknowledging every detected provider) stored in
  `lower_ping_remote.json`; a corrupt consent store fails closed for detected
  games.
- **Forbidden by design:** kernel or TUN/TAP drivers, WinDivert, Npcap, WFP
  callouts, DLL injection, game-memory access, game-process handles,
  default-route/DNS/firewall changes, VPS/relay hosting, hosted traffic
  proxies, and process kills.

Design: [`docs/LOWER_PING_DESIGN.md`](docs/LOWER_PING_DESIGN.md). Owner-run
checks: [`docs/LIVE_CHECKLIST.md`](docs/LIVE_CHECKLIST.md).

### Conservative auto-update
Built behind `auto_update.json` (`auto_update_check` defaults to `false`):
Ed25519-signed manifest verified against `assets/data/update_pubkey.txt`
(placeholder `REPLACE_ME` refuses to run), SHA-256-checked installer, explicit
confirmation before download, staging under `updates/current/Setup.exe`, and
`updates/previous/Setup.exe` for rollback. Nothing installs or executes
silently. Manifest signing is optional and free using the local
`crates/release-sign` tool. See
[`docs/AUTO_UPDATE_DESIGN.md`](docs/AUTO_UPDATE_DESIGN.md).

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
  service/agent, offers a **Create a desktop shortcut** task (checked by
  default, so you can start Radial Launcher from the desktop instead of
  browsing to `%ProgramFiles%\RadialGuard`), and registers the Explorer
  **Open Radial Menu** entries. It is a free unsigned local build;
  `SHA256SUMS.txt` carries its hash.
- **Build from source:**

  ```powershell
  .\build.ps1                 # workspace build, dist\stage\, and dist\Setup.exe
  .\build.ps1 -MediaProxyUrl "https://radial-media.<your-subdomain>.workers.dev"
  cargo build --workspace --release
  .\target\release\launcher-ui.exe
  ```

  `-MediaProxyUrl` (or `RADIAL_MEDIA_PROXY_URL`) bakes the public media Worker
  URL into the build; see [`docs/PROXY.md`](docs/PROXY.md). Without it the
  online media service is off and keyless sources are used.

- **Run the checks** (same gates as CI; counts are tracked in
  [`docs/STATUS.md`](docs/STATUS.md), not typed here):

  ```powershell
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace --release
  node --test tools/test-*.mjs
  node tools/check-doc-links.mjs
  node tools/gen-unsafe-inventory.mjs --check
  node tools/check-committed-secrets.mjs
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
settings.json                 settings (LowerPingEnabled, DisplayMode, OnlineMediaEnabled, optional MediaProxyUrl)
features.json                 feature flags (core flags locked on)
auto_update.json              auto-update preferences (check-only by default)
guard.json                    per-user Guard preferences
media_ids.json                resolved IGDB / SteamGridDB ids per game
install_id.txt                random online-media install id (rate-limit hint, resettable)
keys.json                     legacy DPAPI-encrypted keys (developer own-key path only)
cache_failures.json           per (game, source) failure cache
steam_resolution_cache.json   cached Steam store searches
lower_ping_remote.json        per-game anti-cheat consent (legacy filename)
network_path*.json            legacy files from removed features (presence-checked only)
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
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Architecture and owner decisions (`D-LOCAL-ONLY`) |
| [`docs/EVIDENCE.md`](docs/EVIDENCE.md) | Automated evidence and owner-run measurements |
| [`docs/UNSAFE_INVENTORY.md`](docs/UNSAFE_INVENTORY.md) | Generated list of every `unsafe` occurrence (`tools/gen-unsafe-inventory.mjs`) |
| [`docs/LIVE_CHECKLIST.md`](docs/LIVE_CHECKLIST.md) | Owner-run checks and approval log |
| [`docs/LOWER_PING_DESIGN.md`](docs/LOWER_PING_DESIGN.md) | Local Anti-Spike Mode, Guard coordination, local diagnostics, consent |
| [`docs/GUARD_DESIGN.md`](docs/GUARD_DESIGN.md) | Game Guard and Adaptive Bandwidth Guard v3 |
| [`docs/AUTO_UPDATE_DESIGN.md`](docs/AUTO_UPDATE_DESIGN.md) | Conservative auto-update design |
| [`docs/CINEMATIC_EXPERIENCE_DESIGN.md`](docs/CINEMATIC_EXPERIENCE_DESIGN.md) | Progressive 2.5D ambient scene, parallax, card hover, transitions, opt-out |
| [`docs/ZERO_API_KEY_EXPERIENCE.md`](docs/ZERO_API_KEY_EXPERIENCE.md) | Keyless artwork ladder, online media service toggle, fallbacks |
| [`docs/PROXY.md`](docs/PROXY.md) | IGDB-first online media Worker: architecture, endpoints, limits, privacy, attribution |
| [`docs/SECRETS.md`](docs/SECRETS.md) | Secret storage, Worker-only keys, distribution checks |
| [`docs/RELEASING.md`](docs/RELEASING.md) | Free local release workflow, checksums, optional Ed25519 manifest |
| [`docs/CODEMAP.md`](docs/CODEMAP.md) | Generated Rust source map |
| [`AGENTS.md`](AGENTS.md) | Orientation guide for AI agents |

## License

MIT License. See [`LICENSE`](LICENSE). Third-party notices are in
[`docs/NOTICE.md`](docs/NOTICE.md).
