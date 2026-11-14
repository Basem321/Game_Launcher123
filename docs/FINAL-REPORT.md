# Radial Launcher — Final Delivery Report

Date: 2026-11-13
Scope: media pipeline upgrade (multi-source resolution, failure caching, rate-limit protection, UI actions) plus delivery verification (audit, publish, runtime stress test).

---

## 1. What was delivered

### Phase 1 — Keys & settings
- `AppSettings` carries IGDB / SteamGridDB / Media-Proxy values; secrets are **DPAPI-encrypted** on disk and masked in logs (`****last4`, never the full value).
- `Settings → Media Providers` shows a **Test keys** button that classifies results: OK / invalid key (401, 403) / rate limited (429) / network error / missing key.
- Changing keys clears `MediaFailureCache` so stale failure entries cannot mask the new credentials.
- Attribution text included ("Game data provided by IGDB", "Artwork via SteamGridDB") — see `docs/NOTICE.md`.

### Phase 2 — Source chain
- `GameMediaResolver` runs **Steam → Media Proxy → IGDB → SteamGridDB → Wikipedia → Local fallback**, stops at the first source that supplies image + video, and uses later sources only to fill missing pieces.
- IGDB: artwork + up to 3 YouTube trailers (`VideoIds`), by-ID lookup, HTTP status classification (401/403 → invalid key, 429 → rate limited).
- SteamGridDB: by-ID lookup, ranked hero selection (score first, then 16:9, then area), masked key in traces.
- Wikipedia: keyless fallback with strict similarity (0.85).
- Proxy: `GET {base}/resolve?name=&candidates=` contract implemented in `ProxyMediaService`, documented in `docs/PROXY.md`, reference Cloudflare Worker in `proxy/worker.js` (keys as Secrets, 24h cache, per-IP rate limit 60/10min).

### Phase 3 — Candidate names
- `TitleSanity` rejects junk titles (version-hex, GUID, pure hex, digit-only, generic words like "game"/"win64"); `FolderScanProvider` climbs exe metadata (ProductName → FileDescription) then parent folders for a sane source.
- `NameCandidateGenerator` builds up to 5 candidates with strict (0.95) reduced-name matching.

### Phase 4 — Failure cache & rate-limit protection
- `MediaFailureCache` is per `(UniqueId, source)`: **not-found 7 days**, network error / 429 / other 24 hours, persisted in `cache_failures.json`.
- Blocked sources are skipped before any network call; every skip is visible in `logs\media_lookup.log`.

### Phase 5 — UI actions
- **Rescan Media** (context menu) re-runs the whole chain for one game, bypassing caches.
- **Fix Match** dialog now has three tabs (Steam / IGDB / SteamGridDB) with live search; matches are saved to `overrides.json` which always wins, and both caches are cleared for that game.
- Hero card: multiple video fallback chain (YouTube autoplay muted → next video → poster), logo display, `videoIds` + `logoUrl` passed from `HeroCardView` to `hero.html`.

### Phase 6 — Verification (this report)

---

## 2. Build & tests

- `dotnet build -c Release`: **0 warnings, 0 errors**.
- `dotnet test`: **86 / 86 passed** (xUnit).

Coverage highlights (test file → what it protects):
- `NameCleanerTests`, `NameCandidateGeneratorTests`, `NameNormalizerTests` — candidate generation, cleaning, similarity.
- `TitleSanity` cases inside `NameCandidateGeneratorTests` — junk-title rejection and first-sane climbing.
- `SteamResolverTests` + `NameCleanerTests.AppId480_IsTreatedAsUntrusted_AndRejected` — **AppID 480 (Spacewar) rejection** on all resolver paths.
- `MediaFailureCacheTests` — TTLs (not-found 7d, others 24h), status classification including "rate limited (429)" and "invalid key (401)".
- `MediaPrivacyTests` — `MaskSecret` never leaks the full value, DPAPI round-trip, defaults never override a user's explicit cleared key, HTTP-status classification.
- `IgdbMatchingTests`, `SteamGridDbSelectionTests` — best-match picking and hero ranking (score → aspect → area).
- `DedupTests`, `ProviderAndDedupTests`, `JsonConfigTests`, `VdfParserTests`, `SteamResolverTests`, `RealDiscoveryReportTests` — discovery, library.json v2 schema, VDF parsing.

---

## 3. Source audit (grep)

Patterns searched across `src/`, `assets/`, `examples/`, `tests/`, `README.md`: game titles (dark souls, spacewar, valorant, roblox, bloodborne, tlauncher, elden ring, yharnam, …), personal paths (`basem123`, `C:\Users\…`), and the three API key strings.

| Check | Result | Notes |
|---|---|---|
| Game titles in runtime code | **Clean** | Only "Spacewar" appears in `src/Discovery/SteamIdResolver.cs` comments — required by the AppID-480 blocking feature itself. |
| Personal paths | **Clean** | Hits exist only in `obj/`+`tests/*/obj` NuGet restore artifacts (regenerated locally, not shipped). Test fixtures use neutral `C:\Users\User\...` paths. |
| API keys in source | **3 hits — intentional** | `src/AppSettings.cs` lines 15-17 hold the IGDB/SteamGridDB keys because you explicitly chose hardcoded defaults. ⚠️ Consequence: any build/exe you share contains these keys. If that ever changes, rotate the keys and switch to Settings/DPAPI entry or the `docs/PROXY.md` worker. |
| Example config | **Fixed** | `examples/dark-souls.json` replaced with neutral `examples/example.json` (placeholder names "Game One/Two", generic paths). |
| Third-party minified JS | **False positive** | `assets/web/hls.min.js` matched generic words inside minified library code; no game content. |

---

## 4. Published executable test

Build: `dotnet publish -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true` → **`RadialLauncher.exe` 164 MB** (includes the .NET 8 runtime; no runtime install needed) + `assets\` folder beside it.
The binary was copied to a separate folder (`%TEMP%\opencode\radial-exe-test`) and tested there — not from the repo.

### Open/close stress test — 20 cycles
Method: PowerShell driver launched the published exe, located the radial window via `EnumWindows` (the window is a `WS_EX_TOOLWINDOW`, invisible to `Process.MainWindowHandle`), sampled WorkingSet/Private memory every 50 ms, closed it gracefully with `WM_CLOSE` ~2.5 s after the window appeared, and waited for process exit. Raw data: `%TEMP%\opencode\radial-mem-results2.csv`.

| Metric | Result |
|---|---|
| Cycles | 20 / 20 completed, exit code 0, graceful close every time |
| Peak Working Set (warm cycles) | min 253.6 / median 255.4 / max 259.5 MB |
| Peak Private Memory (warm cycles) | min 152.2 / median 154.3 / max 155.9 MB |
| Memory drift | **-0.2 MB** (avg of cycles 18-20 vs cycles 2-4) → no leak |
| Time per open→close cycle | ~3.3-3.5 s |
| First-ever launch of a new binary path | ~45 s (Windows Defender scans the 164 MB single-file bundle on first run) — documented in README |

During the cycles, `logs\media_lookup.log` confirmed the pipeline behaving correctly under repeated launches: cached failures honored ("retry after 167.9h"), later sources skipped when an earlier source already supplied image+video ("IGDB not queried: Steam already supplied a qualifying image and video"), and Proxy skipped when no Media Proxy URL is configured.

---

## 5. Media report (real run with real keys)

`RadialLauncher.exe --media-report` regenerated `%APPDATA%\RadialLauncher\logs\media-report.md` after clearing caches:

| Game | Result |
|---|---|
| TLauncher | SteamGridDB match (heroes=4, logos=2, grids=7) |
| VALORANT | IGDB (artwork=32) + YouTube video; SGDB filled (29/43/50) |
| Roblox Player | IGDB (artwork=34) + YouTube video |
| Bloodborne | IGDB (artwork=16) + YouTube video |
| Yharnam Together: Bloodborne Seamless Co-op | correct **Local fallback** after 5 candidates across Steam/IGDB/SGDB (mod name, not a store game) |

---

## 6. Failure scenarios — implemented & covered

| Scenario | Behavior | Where |
|---|---|---|
| Invalid key (401/403) | Classified "invalid key (401)", shown by Test keys, recorded in failure cache (24 h) | `IgdbMediaService.ClassifyHttpStatus`, `MediaFailureCache.RecordFromStatus`; tests: `MediaFailureCacheTests`, `MediaPrivacyTests` |
| Rate limited (429) | Classified "rate limited (429)", source sleeps 24 h instead of hammering the API | same as above + `MediaFailureCache.TtlFor` |
| Offline / network error | Request wrapped, classified as network error, 24 h failure entry, chain continues to next source | `GameMediaResolver` catch paths; `MediaFailureCacheTests` |
| No result | 7-day not-found entry per (game, source); report shows "no match after N candidate searches" | `MediaFailureCacheTests` (NotFound 7 d); real example in media-report (Yharnam) |
| Placeholder AppID 480 | Rejected at every resolver path (override, manifest, emulator file, store search) | `SteamIdResolver.IsUntrustedAppId`; tests `NameCleanerTests`, `SteamResolverTests`, `VdfParserTests` |
| Success caching | Steam-resolution + image caches 30-day TTL, ≤20 MB/file; success short-circuits later sources | `media_lookup.log` in the stress run; `RealDiscoveryReportTests` |

---

## 7. Game identity gate (added on request: "Steam + IGDB decide, else not a game")

Rules implemented:
1. **Spacewar / AppID 480 is never a game** — any library entry whose normalized name is "spacewar" or whose AppID is 480 is filtered from every scan and from the cached library at startup (`GameIdentityGate.IsPlaceholderTitle`).
2. **Steam and IGDB are the only identity authorities**; Media Proxy / SteamGridDB / Wikipedia / Local remain artwork-only sources and can never prove or disprove a title.
3. When a full media lookup finds **no verified Steam result** (store search answered "no verified store result") AND **no IGDB match** ("no match after N candidate searches"), with no manual override and not a manual entry, the title is recorded as **not a game for 30 days** (`MediaFailureKind.NotAGame`, source key `GameGate`) and removed from the library on the next scan or via `GameDiscoveryService.EnforceIdentityGate()` (fired by the wheel after fresh verdicts, debounced 2.5 s).
4. **Fail open, never delete on doubt**: network errors (transport failures are classified `network: ...`, never "not found"), HTTP 429/401/403, HTTP 5xx, missing keys, a zero-candidate title, manual entries (`Manual_*`), and manual overrides all keep the game.
5. Recovery paths: "Rescan media" clears the verdict for that game; the verdict expires after 30 days; adding the title to `games.json` keeps it permanently.

Tests: `GameIdentityGateTests` (19 cases) + `MediaFailureCacheTests.GetKind` + 30-day TTL assertion. Suite total: **106 passed / 0 failed, 0 build warnings** (verified).

Live-exe verification (published build, run 2026-11-14): `discovery` log shows
`Placeholder filter removed 1 Spacewar/AppID-480 entr(ies)` and
`Identity gate removed 1 title(s) unknown to both Steam and IGDB`; `cache_failures.json`
records `Steam_5208630|GameGate = NotAGame` (30-day TTL); the saved library contains only
the 9 legitimate titles — no Spacewar, no "Spacewar Test Game".

---

## 8. Dead code removed

| Removed | File |
|---|---|
| `IconExtractor` (unreferenced class) | `src/Discovery/Util/IconExtractor.cs` |
| `Config.Demo()` | `src/Config.cs` |
| `IgdbMediaService.SearchAsync(rawName)` (superseded by `SearchCandidatesAsync`) | `src/IgdbMediaService.cs` |
| `MediaFailureCache.Count` | `src/MediaFailureCache.cs` |
| `AddManualGame` + `LoadManualGames` + `SaveManualGames` + `ManualGamesPath` (games.json is read by `ManualProvider`) | `src/Discovery/GameDiscoveryService.cs` |
| `UnhideGame` + `GetHiddenIds` (no UI or callers) | `src/Discovery/GameDiscoveryService.cs` |
| `PrefetchGames` + `_prefetchThrottler` (the wheel prefetches itself) | `src/SteamMediaService.cs` |
| `ToMarkdown` (report builds its own table) | `src/MediaLookupDiagnostics.cs` |
| `FindSubPathOnAllDrives` | `src/Discovery/Util/DriveHelper.cs` |
| `SetProcessDPIAware` (app.manifest handles DPI) | `src/Native.cs` |
| `Voice.Available` | `src/Voice.cs` |
| `Clamp` + `ApplyCrossfade` | `src/RadialWindow.cs` |
| `OuterMax` + `RefreshGroupIcon` | `src/WheelView.cs` |
| `Icons.ClearCache` (last caller removed) | `src/Icons.cs` |

---

## 9. Known notes
1. **Hardcoded keys**: intentional per your decision (see §3). Do not distribute the exe/source publicly without rotating keys, or deploy `proxy/worker.js` and leave user-side keys empty.
2. **First launch of a fresh build is slow** (~45 s) due to Defender scanning the new single-file binary; warm launches are ~1-3 s. Normal for unsigned single-file bundles; signing would remove it.
3. The auto-close-on-focus-loss behavior of the radial overlay is by design; the stress test closed windows via `WM_CLOSE` to exercise the same graceful path.
4. `build.ps1` produces a framework-dependent single-file (~2.5 MB, requires .NET 8 Desktop Runtime); the self-contained 164 MB variant used in this test runs anywhere without a runtime.

---

## 10. Files touched in this phase

- `examples/example.json` (new, neutral) — replaces `examples/dark-souls.json`.
- `src/Discovery/Providers/FolderScanProvider.cs` — `#nullable enable`, `string?` return for `PickBestExecutable` (cleaner warnings).
- `tests/RadialLauncher.Tests/NameCandidateGeneratorTests.cs` — `#nullable enable`.
- `README.md` — new media chain, identity gate, Rescan/Fix-Match docs, CLI table, storage layout, source tree, test count, first-launch note.
- `docs/FINAL-REPORT.md` — this report.
- **Identity gate**: `src/Discovery/Util/GameIdentityGate.cs` (new), `src/MediaFailureCache.cs` (`NotAGame` + `GetKind`), `src/Discovery/GameDiscoveryService.cs` (filters + `EnforceIdentityGate`), `src/GameMediaResolver.cs` (verdict + network-safe Steam statuses), `src/RadialWindow.cs` (debounced refresh).
- **Dead code sweep**: see §8.
- `tests/RadialLauncher.Tests/GameIdentityGateTests.cs` (new), `tests/RadialLauncher.Tests/MediaFailureCacheTests.cs`.
